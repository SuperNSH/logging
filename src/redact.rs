const MASK: &str = "[REDACTED]";

const RANDOM_LOOKING_MIN_CHARS: usize = 20;
const BEARER_MIN_CHARS: usize = 8;
const SINGLE_WORD_KEYS: [&str; 2] = ["token", "jwt"];
const SUFFIX_KEYS: [&str; 3] = ["token", "password", "secret"];
const AUTH_SCHEMES: [&str; 5] = ["bearer", "basic", "digest", "token", "apikey"];
const SOURCE_SUFFIXES: [&str; 20] = [
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".go", ".java", ".kt", ".swift",
    ".c", ".cc", ".cpp", ".h", ".m", ".cs", ".rb", ".php",
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Rest,
}

type Key = Vec<String>;

pub fn redact(input: &str, keys: &[String]) -> String {
    let keys: Vec<Key> = keys
        .iter()
        .map(|key| segments(key.trim()))
        .filter(|key| !key.is_empty())
        .collect();
    let text: Vec<char> = input.chars().collect();
    let mut masked = Vec::new();
    mask_key_values(&text, &keys, &mut masked);
    mask_url_passwords(&text, &mut masked);
    mask_bearer(&text, &mut masked);
    mask_by_shape(&text, &mut masked);
    rebuild(&text, masked)
}

fn segments(word: &str) -> Key {
    let characters: Vec<char> = word.chars().collect();
    let mut segments = Vec::new();
    let mut current = String::new();
    for (index, &character) in characters.iter().enumerate() {
        if !character.is_alphanumeric() {
            if !current.is_empty() {
                segments.push(std::mem::take(&mut current));
            }
            continue;
        }
        if character.is_uppercase() && !current.is_empty() {
            let previous = characters[index - 1];
            let next_is_lower = characters.get(index + 1).is_some_and(|c| c.is_lowercase());
            if previous.is_lowercase()
                || previous.is_numeric()
                || (previous.is_uppercase() && next_is_lower)
            {
                segments.push(std::mem::take(&mut current));
            }
        }
        current.extend(character.to_lowercase());
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

fn kind_of(name: &str, keys: &[Key]) -> Option<Kind> {
    let segments = segments(name);
    let mut found = None;
    for key in keys {
        let run = segments.windows(key.len()).any(|window| window == key);
        let suffix = key.len() == 1
            && SUFFIX_KEYS.contains(&key[0].as_str())
            && segments.iter().any(|segment| segment.ends_with(&key[0]));
        if !run && !suffix {
            continue;
        }
        let single = key
            .last()
            .is_some_and(|last| SINGLE_WORD_KEYS.contains(&last.as_str()));
        if !single {
            return Some(Kind::Rest);
        }
        found = Some(Kind::Word);
    }
    found
}

fn is_name_char(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '.')
}

fn is_blank(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

fn is_newline(character: char) -> bool {
    matches!(character, '\n' | '\r')
}

fn is_quote(character: char) -> bool {
    matches!(character, '"' | '\'')
}

fn closer_of(character: char) -> Option<char> {
    match character {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

fn skip(text: &[char], mut at: usize, wanted: impl Fn(char) -> bool) -> usize {
    while at < text.len() && wanted(text[at]) {
        at += 1;
    }
    at
}

fn backslashes_before(text: &[char], at: usize, floor: usize) -> usize {
    text[floor..at]
        .iter()
        .rev()
        .take_while(|&&character| character == '\\')
        .count()
}

fn covered(masked: &[(usize, usize)], at: usize) -> bool {
    masked.iter().any(|&(from, to)| from <= at && at < to)
}

fn names(text: &[char]) -> Vec<(usize, usize)> {
    let mut names = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if is_name_char(text[at]) {
            let end = skip(text, at, is_name_char);
            names.push((at, end));
            at = end;
        } else {
            at += 1;
        }
    }
    names
}

fn mask_key_values(text: &[char], keys: &[Key], masked: &mut Vec<(usize, usize)>) {
    if keys.is_empty() {
        return;
    }
    for (start, end) in names(text) {
        if covered(masked, start) {
            continue;
        }
        let name: String = text[start..end].iter().collect();
        let Some(kind) = kind_of(&name, keys) else {
            continue;
        };
        let Some((value, kind)) = value_start(text, &name, end, kind) else {
            continue;
        };
        if let Some(range) = value_range(text, value, kind, keys) {
            masked.push(range);
        }
    }
}

fn value_start(text: &[char], name: &str, end: usize, kind: Kind) -> Option<(usize, Kind)> {
    let mut at = end;
    let quote = skip(text, at, |c| c == '\\');
    if text.get(quote).is_some_and(|&c| is_quote(c)) {
        at = quote + 1;
    }
    at = skip(text, at, is_blank);
    let &separator = text.get(at)?;
    if matches!(separator, ':' | '=') {
        let next = text.get(at + 1).copied();
        if separator == ':' {
            let location = next.is_some_and(|c| c.is_ascii_digit())
                && SOURCE_SUFFIXES.iter().any(|suffix| name.ends_with(suffix));
            if next == Some(':') || location {
                return None;
            }
        }
        let long = next == Some('=') || (separator == '=' && next == Some('>'));
        let after = at + 1 + usize::from(long);
        return Some((skip(text, after, is_blank), kind));
    }
    let flag = name.starts_with('-') && at > end && separator != '-';
    flag.then_some((at, Kind::Word))
}

fn value_range(text: &[char], value: usize, kind: Kind, keys: &[Key]) -> Option<(usize, usize)> {
    let &first = text.get(value)?;
    if is_newline(first) {
        return None;
    }
    let quote = skip(text, value, |c| c == '\\');
    if text.get(quote).is_some_and(|&c| is_quote(c)) {
        let range = quoted(text, quote, quote - value);
        return (range.0 < range.1).then_some(range);
    }
    if closer_of(first).is_some() {
        return Some((value, group_end(text, value)));
    }
    let closer = enclosing(text, value);
    let mut end = match kind {
        Kind::Word => word_end(text, value, closer),
        Kind::Rest => rest_end(text, value, closer, keys),
    };
    if kind == Kind::Word {
        let word: String = text[value..end].iter().collect();
        let next = skip(text, end, is_blank);
        if AUTH_SCHEMES.contains(&word.to_lowercase().as_str()) && next > end {
            end = end.max(word_end(text, next, closer));
        }
    }
    while end > value && text[end - 1].is_whitespace() {
        end -= 1;
    }
    (end > value).then_some((value, end))
}

fn quoted(text: &[char], quote: usize, depth: usize) -> (usize, usize) {
    let start = quote + 1;
    let closing = (start..text.len()).find(|&at| {
        text[at] == text[quote] && backslashes_before(text, at, start) % (2 * (depth + 1)) == depth
    });
    (start, closing.map_or(text.len(), |at| at - depth))
}

fn group_end(text: &[char], open: usize) -> usize {
    let mut closers = Vec::new();
    let mut at = open;
    while at < text.len() {
        let character = text[at];
        if let Some(closer) = closer_of(character) {
            closers.push(closer);
        } else if closers.last() == Some(&character) {
            closers.pop();
            if closers.is_empty() {
                return at + 1;
            }
        } else if is_quote(character) {
            let depth = backslashes_before(text, at, open);
            at = quoted(text, at, depth).1 + depth;
        }
        at += 1;
    }
    text.len()
}

fn enclosing(text: &[char], value: usize) -> Option<char> {
    let line = text[..value]
        .iter()
        .rposition(|&c| is_newline(c))
        .map_or(0, |at| at + 1);
    let mut open: Vec<char> = Vec::new();
    for at in line..value {
        let character = text[at];
        let top = open.last().copied();
        if top.is_some_and(is_quote) {
            if top == Some(character) && backslashes_before(text, at, line) % 2 == 0 {
                open.pop();
            }
        } else if let Some(closer) = closer_of(character) {
            open.push(closer);
        } else if top == Some(character) {
            open.pop();
        } else if is_quote(character) && (at == line || !text[at - 1].is_alphanumeric()) {
            open.push(character);
        }
    }
    open.last().copied()
}

fn starts_key(text: &[char], at: usize, keys: Option<&[Key]>) -> bool {
    let start = skip(text, at, |c| is_blank(c) || is_quote(c) || c == '\\');
    if !text
        .get(start)
        .is_some_and(|&c| c.is_alphabetic() || c == '_')
    {
        return false;
    }
    let end = skip(text, start, is_name_char);
    let mut separator = skip(text, end, |c| is_quote(c) || c == '\\');
    separator = skip(text, separator, is_blank);
    match text.get(separator) {
        Some('=') => true,
        Some(':') => {
            let spaced = text
                .get(separator + 1)
                .is_none_or(|&c| c.is_whitespace() || is_quote(c) || c == '\\');
            let known = keys.is_none_or(|keys| {
                let name: String = text[start..end].iter().collect();
                kind_of(&name, keys).is_some()
            });
            spaced && known
        }
        _ => false,
    }
}

fn ends_value(text: &[char], at: usize, closer: Option<char>) -> bool {
    Some(text[at]) == closer
        || (matches!(text[at], ',' | ';' | '&') && starts_key(text, at + 1, None))
}

fn word_end(text: &[char], from: usize, closer: Option<char>) -> usize {
    let mut at = from;
    while at < text.len() {
        if text[at].is_whitespace() {
            let next = skip(text, at, is_blank);
            if text.get(next) == Some(&'{') {
                return group_end(text, next);
            }
            break;
        }
        if ends_value(text, at, closer) {
            break;
        }
        if closer_of(text[at]).is_some() {
            at = group_end(text, at);
        } else {
            at += 1;
        }
    }
    at
}

fn rest_end(text: &[char], from: usize, closer: Option<char>, keys: &[Key]) -> usize {
    let mut at = from;
    while at < text.len() {
        if is_newline(text[at]) || ends_value(text, at, closer) {
            break;
        }
        if text[at].is_whitespace() {
            let next = skip(text, at, is_blank);
            let flag = text[next..].starts_with(&['-', '-']);
            if flag || starts_key(text, next, Some(keys)) {
                break;
            }
        }
        if closer_of(text[at]).is_some() {
            at = group_end(text, at);
        } else {
            at += 1;
        }
    }
    at
}

fn mask_url_passwords(text: &[char], masked: &mut Vec<(usize, usize)>) {
    for at in 0..text.len() {
        if !text[at..].starts_with(&[':', '/', '/']) {
            continue;
        }
        let start = at + 3;
        let end = skip(text, start, |c| {
            !c.is_whitespace() && !matches!(c, '/' | '?' | '#' | '"' | '\'' | '<' | '>')
        });
        let authority = &text[start..end];
        let Some(host) = authority.iter().rposition(|&c| c == '@') else {
            continue;
        };
        if let Some(colon) = authority[..host].iter().position(|&c| c == ':')
            && colon + 1 < host
        {
            masked.push((start + colon + 1, start + host));
        }
    }
}

fn mask_bearer(text: &[char], masked: &mut Vec<(usize, usize)>) {
    for (start, end) in names(text) {
        let name: String = text[start..end].iter().collect();
        if !name.eq_ignore_ascii_case("bearer") {
            continue;
        }
        let value = skip(text, end, is_blank);
        let mut stop = skip(text, value, |c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~' | '+' | '/' | '=')
        });
        while stop > value && text[stop - 1] == '.' {
            stop -= 1;
        }
        if value > end
            && stop >= value + BEARER_MIN_CHARS
            && text[value..stop].iter().any(char::is_ascii_digit)
        {
            masked.push((value, stop));
        }
    }
}

fn is_word_char(character: char) -> bool {
    !character.is_whitespace()
        && !matches!(
            character,
            ',' | ';'
                | ':'
                | '"'
                | '\''
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | '='
                | '&'
                | '?'
                | '#'
        )
}

fn mask_by_shape(text: &[char], masked: &mut Vec<(usize, usize)>) {
    let mut at = 0;
    while at < text.len() {
        if !is_word_char(text[at]) {
            at += 1;
            continue;
        }
        let end = skip(text, at, is_word_char);
        if !covered(masked, at) {
            if is_random_looking(&text[at..end]) {
                masked.push((at, end));
            } else {
                mask_emails(text, (at, end), masked);
            }
        }
        at = end;
    }
}

fn mask_emails(text: &[char], (start, end): (usize, usize), masked: &mut Vec<(usize, usize)>) {
    let trimmed = |c: char| matches!(c, '.' | '!' | '-' | '|' | '*' | '`' | '/' | '\\');
    let mut from = start;
    for piece in text[start..end].split(|&c| matches!(c, '/' | '\\')) {
        let mut first = from;
        let mut last = from + piece.len();
        from = last + 1;
        while first < last && trimmed(text[first]) {
            first += 1;
        }
        while last > first && trimmed(text[last - 1]) {
            last -= 1;
        }
        if is_email(&text[first..last]) && !covered(masked, first) {
            masked.push((first, last));
        }
    }
}

fn is_email(word: &[char]) -> bool {
    let word: String = word.iter().collect();
    let Some((name, domain)) = word.split_once('@') else {
        return false;
    };
    if name.is_empty() || domain.contains('@') {
        return false;
    }
    let Some((_, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic)
}

fn is_random_looking(word: &[char]) -> bool {
    word.len() >= RANDOM_LOOKING_MIN_CHARS
        && word.iter().any(char::is_ascii_digit)
        && word.iter().any(|c| c.is_alphabetic())
}

fn rebuild(text: &[char], mut masked: Vec<(usize, usize)>) -> String {
    masked.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in masked {
        match merged.last_mut() {
            Some(last) if start < last.1 => last.1 = last.1.max(end),
            _ if start < end => merged.push((start, end)),
            _ => {}
        }
    }
    let mut output = String::with_capacity(text.len());
    let mut copied = 0;
    for (start, end) in merged {
        output.extend(&text[copied..start]);
        output.push_str(MASK);
        copied = end;
    }
    output.extend(&text[copied..]);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn key_values_are_masked_in_every_shape() {
        let keys = keys(&["token", "password"]);
        assert_eq!(redact("token=abc123", &keys), "token=[REDACTED]");
        assert_eq!(redact("TOKEN: hunter2", &keys), "TOKEN: [REDACTED]");
        assert_eq!(
            redact(r#""password": "hunter2", "safe": "kept""#, &keys),
            r#""password": "[REDACTED]", "safe": "kept""#
        );
        assert_eq!(redact("token:", &keys), "token:");
        assert_eq!(redact("nothing here", &keys), "nothing here");
    }

    #[test]
    fn emails_and_long_tokens_are_masked_without_a_key() {
        assert_eq!(redact("mail me@example.org", &[]), "mail [REDACTED]");
        assert_eq!(redact("id 3f2A9dQwLm4Zx7Cv1Bn5Kj", &[]), "id [REDACTED]");
        assert_eq!(redact("a@b", &[]), "a@b");
        assert_eq!(redact("plain words stay", &[]), "plain words stay");
    }

    #[test]
    fn a_masked_word_before_a_key_value_is_masked_too() {
        let keys = keys(&["token"]);
        assert_eq!(
            redact("mail me@example.org token=abc", &keys),
            "mail [REDACTED] token=[REDACTED]"
        );
        assert_eq!(
            redact("me@example.org token=abc id 3f2A9dQwLm4Zx7Cv1Bn5Kj", &keys),
            "[REDACTED] token=[REDACTED] id [REDACTED]"
        );
    }
}
