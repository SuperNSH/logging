const MASK = "[REDACTED]";

const RANDOM_LOOKING_MIN_CHARS = 20;

type Range = [number, number];

export function redact(input: string, keys: readonly string[]): string {
  const wanted = keys.map((key) => key.trim().toLowerCase()).filter((key) => key !== "");
  const characters = Array.from(input);
  const words = wordRanges(characters);
  const masked: Range[] = [];
  maskKeyValues(characters, words, wanted, masked);
  maskByShape(characters, words, masked);
  masked.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  return rebuild(characters, masked);
}

function wordRanges(characters: readonly string[]): Range[] {
  const ranges: Range[] = [];
  let start: number | null = null;
  for (const [index, character] of characters.entries()) {
    if (isWordChar(character)) {
      if (start === null) start = index;
    } else if (start !== null) {
      ranges.push([start, index]);
      start = null;
    }
  }
  if (start !== null) ranges.push([start, characters.length]);
  return ranges;
}

const VALUE_PUNCTUATION = ",;:\"'()[]{}<>=";

function isWordChar(character: string): boolean {
  return !/\s/.test(character) && !VALUE_PUNCTUATION.includes(character);
}

function maskKeyValues(
  characters: readonly string[],
  words: readonly Range[],
  keys: readonly string[],
  masked: Range[],
): void {
  for (let position = 0; position < words.length; position += 1) {
    const range = words[position];
    if (range === undefined) continue;
    const [start, end] = range;
    const key = characters.slice(start, end).join("").toLowerCase();
    if (!keys.includes(key)) continue;
    const next = words[position + 1];
    if (next === undefined) continue;
    const [valueStart, valueEnd] = next;
    const separator = characters
      .slice(end, valueStart)
      .join("")
      .split("")
      .filter((character) => character !== " " && character !== '"' && character !== "'")
      .join("");
    if (!/^[:=]+$/.test(separator)) continue;
    if (!masked.some(([from]) => from === valueStart)) masked.push([valueStart, valueEnd]);
  }
}

function maskByShape(characters: readonly string[], words: readonly Range[], masked: Range[]): void {
  for (const range of words) {
    const [start, end] = range;
    if (masked.some(([from, until]) => from <= start && start < until)) continue;
    const word = characters.slice(start, end).join("");
    if (isEmail(word) || isRandomLooking(word)) masked.push([start, end]);
  }
}

function isEmail(word: string): boolean {
  const at = word.indexOf("@");
  if (at < 1) return false;
  const domain = word.slice(at + 1);
  if (domain.includes("@")) return false;
  const dot = domain.lastIndexOf(".");
  if (dot === -1) return false;
  const tld = Array.from(domain.slice(dot + 1));
  return tld.length >= 2 && tld.every((character) => /\p{L}/u.test(character));
}

function isRandomLooking(word: string): boolean {
  const characters = Array.from(word);
  return (
    characters.length >= RANDOM_LOOKING_MIN_CHARS &&
    characters.some((character) => character >= "0" && character <= "9") &&
    characters.some((character) => /\p{L}/u.test(character))
  );
}

function rebuild(characters: readonly string[], masked: readonly Range[]): string {
  let output = "";
  let copied = 0;
  for (const [start, end] of masked) {
    if (start < copied || start >= end) continue;
    output += characters.slice(copied, start).join("");
    output += MASK;
    copied = end;
  }
  return output + characters.slice(copied).join("");
}
