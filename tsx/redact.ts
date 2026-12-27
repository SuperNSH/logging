const MASK = "[REDACTED]";

const RANDOM_LOOKING_MIN_CHARS = 20;
const BEARER_MIN_CHARS = 8;
const SINGLE_WORD_KEYS: readonly string[] = ["token", "jwt"];
const SUFFIX_KEYS: readonly string[] = ["token", "password", "secret"];
const AUTH_SCHEMES: readonly string[] = ["bearer", "basic", "digest", "token", "apikey"];
const SOURCE_SUFFIXES: readonly string[] = [
  ".rs", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".go", ".java", ".kt", ".swift",
  ".c", ".cc", ".cpp", ".h", ".m", ".cs", ".rb", ".php",
];

type Kind = "word" | "rest";
type Range = [number, number];
type Key = string[];
type Text = readonly string[];
type Test = (character: string) => boolean;

export function redact(input: string, keys: readonly string[]): string {
  const wanted = keys.map((key) => segments(key.trim())).filter((key) => key.length > 0);
  const text = Array.from(input);
  const masked: Range[] = [];
  maskKeyValues(text, wanted, masked);
  maskUrlPasswords(text, masked);
  maskBearer(text, masked);
  maskByShape(text, masked);
  return rebuild(text, masked);
}

const isUpper: Test = (c) => /\p{Uppercase}/u.test(c);
const isLower: Test = (c) => /\p{Lowercase}/u.test(c);
const isLetter: Test = (c) => /\p{Alphabetic}/u.test(c);
const isNumber: Test = (c) => /\p{N}/u.test(c);
const isDigit: Test = (c) => c >= "0" && c <= "9";
const isNameChar: Test = (c) => isLetter(c) || isNumber(c) || c === "_" || c === "-" || c === ".";
const isBlank: Test = (c) => c === " " || c === "\t";
const isNewline: Test = (c) => c === "\n" || c === "\r";
const isSpace: Test = (c) => /\s/.test(c);
const isQuote: Test = (c) => c === '"' || c === "'";
const isBackslash: Test = (c) => c === "\\";

function segments(word: string): Key {
  const characters = Array.from(word);
  const found: Key = [];
  let current = "";
  characters.forEach((character, index) => {
    if (!isLetter(character) && !isNumber(character)) {
      if (current !== "") found.push(current);
      current = "";
      return;
    }
    if (isUpper(character) && current !== "") {
      const previous = characters[index - 1] ?? "";
      const nextIsLower = isLower(characters[index + 1] ?? "");
      if (isLower(previous) || isNumber(previous) || (isUpper(previous) && nextIsLower)) {
        found.push(current);
        current = "";
      }
    }
    current += character.toLowerCase();
  });
  if (current !== "") found.push(current);
  return found;
}

function kindOf(name: string, keys: readonly Key[]): Kind | null {
  const parts = segments(name);
  let found: Kind | null = null;
  for (const key of keys) {
    const run = parts.some((_, start) => key.every((part, offset) => parts[start + offset] === part));
    const only = key[0] ?? "";
    const suffix = key.length === 1 && SUFFIX_KEYS.includes(only) && parts.some((part) => part.endsWith(only));
    if (!run && !suffix) continue;
    if (!SINGLE_WORD_KEYS.includes(key[key.length - 1] ?? "")) return "rest";
    found = "word";
  }
  return found;
}

function closerOf(character: string): string | null {
  if (character === "(") return ")";
  if (character === "[") return "]";
  if (character === "{") return "}";
  return null;
}

function at(text: Text, index: number): string {
  return text[index] ?? "";
}

function skip(text: Text, from: number, wanted: Test): number {
  let index = from;
  while (index < text.length && wanted(at(text, index))) index += 1;
  return index;
}

function backslashesBefore(text: Text, index: number, floor: number): number {
  let count = 0;
  while (index - count - 1 >= floor && at(text, index - count - 1) === "\\") count += 1;
  return count;
}

function covered(masked: readonly Range[], index: number): boolean {
  return masked.some(([from, to]) => from <= index && index < to);
}

function names(text: Text): Range[] {
  const found: Range[] = [];
  let index = 0;
  while (index < text.length) {
    if (isNameChar(at(text, index))) {
      const end = skip(text, index, isNameChar);
      found.push([index, end]);
      index = end;
    } else {
      index += 1;
    }
  }
  return found;
}

function slice(text: Text, from: number, to: number): string {
  return text.slice(from, to).join("");
}

function maskKeyValues(text: Text, keys: readonly Key[], masked: Range[]): void {
  if (keys.length === 0) return;
  for (const [start, end] of names(text)) {
    if (covered(masked, start)) continue;
    const name = slice(text, start, end);
    const kind = kindOf(name, keys);
    if (kind === null) continue;
    const value = valueStart(text, name, end, kind);
    if (value === null) continue;
    const range = valueRange(text, value[0], value[1], keys);
    if (range !== null) masked.push(range);
  }
}

function valueStart(text: Text, name: string, end: number, kind: Kind): [number, Kind] | null {
  let index = end;
  const quote = skip(text, index, isBackslash);
  if (isQuote(at(text, quote))) index = quote + 1;
  index = skip(text, index, isBlank);
  const separator = at(text, index);
  if (separator === "") return null;
  if (separator === ":" || separator === "=") {
    const next = at(text, index + 1);
    if (separator === ":") {
      const location = isDigit(next) && SOURCE_SUFFIXES.some((suffix) => name.endsWith(suffix));
      if (next === ":" || location) return null;
    }
    const long = next === "=" || (separator === "=" && next === ">");
    return [skip(text, index + (long ? 2 : 1), isBlank), kind];
  }
  const flag = name.startsWith("-") && index > end && separator !== "-";
  return flag ? [index, "word"] : null;
}

function valueRange(text: Text, value: number, kind: Kind, keys: readonly Key[]): Range | null {
  const first = at(text, value);
  if (first === "" || isNewline(first)) return null;
  const quote = skip(text, value, isBackslash);
  if (isQuote(at(text, quote))) {
    const range = quoted(text, quote, quote - value);
    return range[0] < range[1] ? range : null;
  }
  if (closerOf(first) !== null) return [value, groupEnd(text, value)];
  const closer = enclosing(text, value);
  let end = kind === "word" ? wordEnd(text, value, closer) : restEnd(text, value, closer, keys);
  if (kind === "word") {
    const next = skip(text, end, isBlank);
    if (AUTH_SCHEMES.includes(slice(text, value, end).toLowerCase()) && next > end) {
      end = Math.max(end, wordEnd(text, next, closer));
    }
  }
  while (end > value && isSpace(at(text, end - 1))) end -= 1;
  return end > value ? [value, end] : null;
}

function quoted(text: Text, quote: number, depth: number): Range {
  const start = quote + 1;
  for (let index = start; index < text.length; index += 1) {
    if (at(text, index) === at(text, quote) && backslashesBefore(text, index, start) % (2 * (depth + 1)) === depth) {
      return [start, index - depth];
    }
  }
  return [start, text.length];
}

function groupEnd(text: Text, open: number): number {
  const closers: string[] = [];
  let index = open;
  while (index < text.length) {
    const character = at(text, index);
    const closer = closerOf(character);
    if (closer !== null) {
      closers.push(closer);
    } else if (closers[closers.length - 1] === character) {
      closers.pop();
      if (closers.length === 0) return index + 1;
    } else if (isQuote(character)) {
      const depth = backslashesBefore(text, index, open);
      index = quoted(text, index, depth)[1] + depth;
    }
    index += 1;
  }
  return text.length;
}

function enclosing(text: Text, value: number): string | null {
  let line = value;
  while (line > 0 && !isNewline(at(text, line - 1))) line -= 1;
  const open: string[] = [];
  for (let index = line; index < value; index += 1) {
    const character = at(text, index);
    const top = open[open.length - 1] ?? "";
    const closer = closerOf(character);
    if (isQuote(top)) {
      if (top === character && backslashesBefore(text, index, line) % 2 === 0) open.pop();
    } else if (closer !== null) {
      open.push(closer);
    } else if (top === character) {
      open.pop();
    } else if (isQuote(character) && (index === line || !/[\p{Alphabetic}\p{N}]/u.test(at(text, index - 1)))) {
      open.push(character);
    }
  }
  return open[open.length - 1] ?? null;
}

function startsKey(text: Text, from: number, keys: readonly Key[] | null): boolean {
  const start = skip(text, from, (c) => isBlank(c) || isQuote(c) || isBackslash(c));
  if (!isLetter(at(text, start)) && at(text, start) !== "_") return false;
  const end = skip(text, start, isNameChar);
  const separator = skip(text, skip(text, end, (c) => isQuote(c) || isBackslash(c)), isBlank);
  if (at(text, separator) === "=") return true;
  if (at(text, separator) !== ":") return false;
  const next = at(text, separator + 1);
  const spaced = next === "" || isSpace(next) || isQuote(next) || isBackslash(next);
  return spaced && (keys === null || kindOf(slice(text, start, end), keys) !== null);
}

function endsValue(text: Text, index: number, closer: string | null): boolean {
  const character = at(text, index);
  return character === closer || (",;&".includes(character) && startsKey(text, index + 1, null));
}

function wordEnd(text: Text, from: number, closer: string | null): number {
  let index = from;
  while (index < text.length) {
    if (isSpace(at(text, index))) {
      const next = skip(text, index, isBlank);
      if (at(text, next) === "{") return groupEnd(text, next);
      break;
    }
    if (endsValue(text, index, closer)) break;
    index = closerOf(at(text, index)) !== null ? groupEnd(text, index) : index + 1;
  }
  return index;
}

function restEnd(text: Text, from: number, closer: string | null, keys: readonly Key[]): number {
  let index = from;
  while (index < text.length) {
    if (isNewline(at(text, index)) || endsValue(text, index, closer)) break;
    if (isSpace(at(text, index))) {
      const next = skip(text, index, isBlank);
      const flag = at(text, next) === "-" && at(text, next + 1) === "-";
      if (flag || startsKey(text, next, keys)) break;
    }
    index = closerOf(at(text, index)) !== null ? groupEnd(text, index) : index + 1;
  }
  return index;
}

function maskUrlPasswords(text: Text, masked: Range[]): void {
  for (let index = 0; index < text.length; index += 1) {
    if (at(text, index) !== ":" || at(text, index + 1) !== "/" || at(text, index + 2) !== "/") continue;
    const start = index + 3;
    const end = skip(text, start, (c) => !isSpace(c) && !"/?#\"'<>".includes(c));
    const authority = text.slice(start, end);
    const host = authority.lastIndexOf("@");
    if (host === -1) continue;
    const colon = authority.slice(0, host).indexOf(":");
    if (colon !== -1 && colon + 1 < host) masked.push([start + colon + 1, start + host]);
  }
}

function maskBearer(text: Text, masked: Range[]): void {
  for (const [start, end] of names(text)) {
    if (slice(text, start, end).toLowerCase() !== "bearer") continue;
    const value = skip(text, end, isBlank);
    let stop = skip(text, value, (c) => /[A-Za-z0-9\-._~+/=]/.test(c));
    while (stop > value && at(text, stop - 1) === ".") stop -= 1;
    if (value > end && stop >= value + BEARER_MIN_CHARS && text.slice(value, stop).some(isDigit)) {
      masked.push([value, stop]);
    }
  }
}

const isWordChar: Test = (c) => !isSpace(c) && !",;:\"'()[]{}<>=&?#".includes(c);

function maskByShape(text: Text, masked: Range[]): void {
  let index = 0;
  while (index < text.length) {
    if (!isWordChar(at(text, index))) {
      index += 1;
      continue;
    }
    const end = skip(text, index, isWordChar);
    if (!covered(masked, index)) {
      if (isRandomLooking(text.slice(index, end))) masked.push([index, end]);
      else maskEmails(text, index, end, masked);
    }
    index = end;
  }
}

function maskEmails(text: Text, start: number, end: number, masked: Range[]): void {
  const trimmed: Test = (c) => ".!-|*`/\\".includes(c);
  let from = start;
  for (let index = start; index <= end; index += 1) {
    const character = at(text, index);
    if (index < end && character !== "/" && character !== "\\") continue;
    let first = from;
    let last = index;
    from = index + 1;
    while (first < last && trimmed(at(text, first))) first += 1;
    while (last > first && trimmed(at(text, last - 1))) last -= 1;
    if (isEmail(slice(text, first, last)) && !covered(masked, first)) masked.push([first, last]);
  }
}

function isEmail(word: string): boolean {
  const sign = word.indexOf("@");
  if (sign < 1) return false;
  const domain = word.slice(sign + 1);
  if (domain.includes("@")) return false;
  const dot = domain.lastIndexOf(".");
  if (dot === -1) return false;
  const tld = Array.from(domain.slice(dot + 1));
  return tld.length >= 2 && tld.every(isLetter);
}

function isRandomLooking(word: Text): boolean {
  return word.length >= RANDOM_LOOKING_MIN_CHARS && word.some(isDigit) && word.some(isLetter);
}

function rebuild(text: Text, masked: Range[]): string {
  masked.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const merged: Range[] = [];
  for (const [start, end] of masked) {
    const last = merged[merged.length - 1];
    if (last !== undefined && start < last[1]) last[1] = Math.max(last[1], end);
    else if (start < end) merged.push([start, end]);
  }
  let output = "";
  let copied = 0;
  for (const [start, end] of merged) {
    output += slice(text, copied, start) + MASK;
    copied = end;
  }
  return output + text.slice(copied).join("");
}
