const MASK: &str = "[REDACTED]";

const RANDOM_LOOKING_MIN_CHARS: usize = 20;

pub fn redact(input: &str, keys: &[String]) -> String {
    let keys: Vec<String> = keys
        .iter()
        .map(|key| key.trim().to_ascii_lowercase())
        .filter(|key| !key.is_empty())
        .collect();
    let words = words(input);
    let mut masked: Vec<(usize, usize)> = Vec::new();
    mask_key_values(input, &words, &keys, &mut masked);
    mask_by_shape(input, &words, &mut masked);
    masked.sort_unstable();
    rebuild(input, &masked)
}

fn words(input: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for (index, character) in input.char_indices() {
        if is_word_char(character) {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(begin) = start.take() {
            ranges.push((begin, index));
        }
    }
    if let Some(begin) = start {
        ranges.push((begin, input.len()));
    }
    ranges
}

fn is_word_char(character: char) -> bool {
    !character.is_whitespace()
        && !matches!(
            character,
            ',' | ';' | ':' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '='
        )
}

fn mask_key_values(
    input: &str,
    words: &[(usize, usize)],
    keys: &[String],
    masked: &mut Vec<(usize, usize)>,
) {
    for (position, &(start, end)) in words.iter().enumerate() {
        let key = input[start..end].to_ascii_lowercase();
        if !keys.contains(&key) {
            continue;
        }
        let Some(&(value_start, value_end)) = words.get(position + 1) else {
            continue;
        };
        let separator: String = input[end..value_start]
            .chars()
            .filter(|&character| !matches!(character, ' ' | '"' | '\''))
            .collect();
        let mut characters = separator.chars();
        let introduces = matches!(characters.next(), Some(':' | '='));
        if !introduces || characters.any(|character| character != ':' && character != '=') {
            continue;
        }
        if !masked.iter().any(|&(from, _)| from == value_start) {
            masked.push((value_start, value_end));
        }
    }
}

fn mask_by_shape(input: &str, words: &[(usize, usize)], masked: &mut Vec<(usize, usize)>) {
    for &(start, end) in words {
        if masked
            .iter()
            .any(|&(from, until)| from <= start && start < until)
        {
            continue;
        }
        let word = &input[start..end];
        if is_email(word) || is_random_looking(word) {
            masked.push((start, end));
        }
    }
}

fn is_email(word: &str) -> bool {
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

fn is_random_looking(word: &str) -> bool {
    word.chars().count() >= RANDOM_LOOKING_MIN_CHARS
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().any(char::is_alphabetic)
}

fn rebuild(input: &str, masked: &[(usize, usize)]) -> String {
    let mut output = String::with_capacity(input.len());
    let mut copied = 0;
    for &(start, end) in masked {
        if start < copied || start >= end {
            continue;
        }
        output.push_str(&input[copied..start]);
        output.push_str(MASK);
        copied = end;
    }
    output.push_str(&input[copied..]);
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
