const CELL = /(?<!\\)\|/;

/** Markdown as the words that a reader sees. A row of a table arrives below its own heading and rule. */
export function plainWords(text) {
  const row = text.startsWith("|") && text.split("\n").slice(2);
  const words = row
    ? row
        .flatMap((line) => line.split(CELL))
        .map((cell) => cell.trim())
        .filter(Boolean)
        .join(", ")
    : text;
  return words
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\*\*|`/g, "")
    .replace(/\\([|_*<>[\]{}])/g, "$1");
}
