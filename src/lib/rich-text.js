// A rich text is `{ blocks: [{ id, type, data }] }`. Formatted text is a list of pieces and never HTML.
const MARKS = ["bold", "italic", "strike", "code", "link"];
/** What a field without a list of its own allows. The server has the same one. */
const EARLIER = ["header", "list", "quote", "code", "delimiter"];
export const MOST_BLOCKS = 500;
export const DEEPEST_LIST = 4;

/** What a person can add, in the order of the menu. `kind` is the name in the rules of a field, `about` says what it is for. */
export const BLOCKS = [
  { id: "text", name: "Text", about: "Plain sentences", type: "paragraph" },
  { id: "header", name: "Heading", about: "For a part of the text", type: "header", kind: "header" },
  { id: "dots", name: "List with dots", about: "In any order", type: "list", style: "unordered", kind: "list" },
  {
    id: "numbers",
    name: "List with numbers",
    about: "One after the other",
    type: "list",
    style: "ordered",
    kind: "list",
  },
  { id: "checklist", name: "Checklist", about: "Items to tick", type: "list", style: "checklist", kind: "checklist" },
  { id: "quote", name: "Quote", about: "With its source", type: "quote", kind: "quote" },
  { id: "image", name: "Picture", about: "From Media, with a caption", type: "image", kind: "image" },
  { id: "table", name: "Table", about: "Rows and columns", type: "table", kind: "table" },
  { id: "code", name: "Code", about: "Shown exactly as typed", type: "code", kind: "code" },
  { id: "delimiter", name: "Line", about: "Between two parts", type: "delimiter", kind: "delimiter" },
];
/** The words of the inspector, in the same order. */
export const BLOCK_RULES = [
  ["header", "Headings"],
  ["list", "Lists"],
  ["checklist", "Checklists"],
  ["quote", "Quotes"],
  ["image", "Pictures"],
  ["table", "Tables"],
  ["code", "Code"],
  ["delimiter", "Lines"],
];

export const allowedBlocks = (shape) => shape.blocks ?? EARLIER;
export const largestHeading = (shape) => shape.largest_heading ?? 2;
export const offeredBlocks = (shape) => BLOCKS.filter(({ kind }) => !kind || allowedBlocks(shape).includes(kind));

const LINK = /^(https?:\/\/[^\s\\]+|mailto:[^\s\\]+|tel:[^\s\\]+|\/(?!\/)[^\s\\]*|#[^\s\\]*)$/i;
export const isLink = (address) => LINK.test(address) && address.length <= 2048;
export const WRONG_LINK = "This link does not work. Start with https://, mailto:, tel:, a slash or #.";

export const newId = () => crypto.randomUUID().replaceAll("-", "").slice(0, 10);

const looksLike = (one, other) => MARKS.every((mark) => (one[mark] || undefined) === (other[mark] || undefined));
const piece = (text, from) => ({
  text,
  ...Object.fromEntries(MARKS.filter((mark) => from[mark]).map((m) => [m, from[m]])),
});

/** Pieces that look the same become one, as the server stores them. */
export function tidy(pieces) {
  const done = [];
  for (const one of pieces) {
    const last = done.at(-1);
    if (!one.text) continue;
    if (last && looksLike(last, one)) last.text += one.text;
    else done.push(piece(one.text, one));
  }
  return done;
}

export const textOf = (pieces) => pieces.map(({ text }) => text).join("");

/** The pieces between two places, counted in characters. */
export function cut(pieces, from, to = Infinity) {
  let at = 0;
  const found = pieces.map((one) => {
    const start = at;
    at += one.text.length;
    return piece(one.text.slice(Math.max(0, from - start), Math.max(0, to - start)), one);
  });
  return tidy(found);
}

/** Whether every letter between two places has this mark. */
export function hasMark(pieces, from, to, mark) {
  const chosen = cut(pieces, from, to);
  return chosen.length > 0 && chosen.every((one) => one[mark]);
}

/** Sets a mark between two places, or takes it away without a `value`. */
export function setMark(pieces, from, to, mark, value) {
  return tidy([
    ...cut(pieces, 0, from),
    ...cut(pieces, from, to).map((one) => ({ ...one, [mark]: value || undefined })),
    ...cut(pieces, to),
  ]);
}

const NAMES = { unordered: "list with dots", ordered: "list with numbers", checklist: "checklist" };
export function blockName({ type, data }) {
  if (type === "header") return `heading ${data.level}`;
  if (type === "list") return NAMES[data.style];
  return { paragraph: "text", quote: "quote", image: "picture", table: "table", code: "code" }[type] ?? "line";
}

const stylesIn = (items) => items.flatMap(({ style, items = [] }) => [...(style ? [style] : []), ...stylesIn(items)]);
const kindsOf = ({ type, data }) =>
  type === "list"
    ? [data.style, ...stylesIn(data.items)].map((style) => (style === "checklist" ? "checklist" : "list"))
    : type === "paragraph"
      ? []
      : [type];

/** What a field does not take of this block, such as "Tables", or nothing. */
export function refusedKind(block, shape) {
  const allowed = allowedBlocks(shape);
  const wrong = kindsOf(block).find((kind) => !allowed.includes(kind));
  return wrong && (BLOCK_RULES.find(([kind]) => kind === wrong)?.[1] ?? "These blocks");
}

/** Why a field does not take this block, in words, or nothing. */
export function refusedBlock(block, shape) {
  const wrong = refusedKind(block, shape);
  if (wrong) return `${wrong} are not allowed in this field.`;
  if (block.type === "header" && block.data.level < largestHeading(shape)) {
    return `Headings in this field start at heading ${largestHeading(shape)}.`;
  }
}

/** The lines of a block, as pieces. A picture and a line have none. */
export function linesOf({ type, data }) {
  const items = (list) => list.flatMap(({ content, items: below = [] }) => [content, ...items(below)]);
  switch (type) {
    case "paragraph":
    case "header":
      return [data.text];
    case "quote":
      return [data.text, data.caption ?? []].filter((line, index) => !index || line.length);
    case "list":
      return items(data.items);
    case "table":
      return data.content.map((row) => row.flatMap((cell, index) => (index ? [{ text: ", " }, ...cell] : cell)));
    case "code":
      return data.code ? [[{ text: data.code }]] : [];
    default:
      return data.caption?.length ? [data.caption] : [];
  }
}

const joined = (lines) => tidy(lines.flatMap((line, index) => (index ? [{ text: "\n" }, ...line] : line)));
const linesIn = (pieces) => {
  const lines = [[]];
  for (const one of pieces) {
    one.text.split("\n").forEach((text, index) => {
      if (index) lines.push([]);
      if (text) lines.at(-1).push({ ...one, text });
    });
  }
  return lines;
};

/** A block with nothing in it. */
export function emptyBlock({ type, style }, shape) {
  const data = {
    paragraph: () => ({ text: [] }),
    header: () => ({ text: [], level: largestHeading(shape) }),
    list: () => ({ style, items: [{ content: [], items: [] }] }),
    quote: () => ({ text: [], caption: [] }),
    image: () => ({ media: null, caption: [] }),
    table: () => ({ withHeadings: true, content: [0, 1].map(() => [0, 1].map(() => [])) }),
    code: () => ({ code: "" }),
    delimiter: () => ({}),
  }[type]();
  return { type, data };
}

/** The same words as another block. `to` is `{ type, level, style }`. The ID stays. */
export function turnInto(block, { type, level, style }) {
  if (type === "list" && block.type === "list") {
    const plain = (items) =>
      items.map(({ content, items: below = [], meta }) => ({
        content,
        ...(style === "checklist" && { meta: { checked: meta?.checked ?? false } }),
        items: plain(below),
      }));
    return { ...block, data: { style, items: plain(block.data.items) } };
  }
  const lines = linesOf(block);
  const text = joined(lines);
  const data = {
    paragraph: () => ({ text }),
    header: () => ({ text, level }),
    quote: () => ({ text, caption: [] }),
    list: () => ({
      style,
      items: (text.length ? linesIn(text) : [[]]).map((content) => ({
        content,
        ...(style === "checklist" && { meta: { checked: false } }),
        items: [],
      })),
    }),
  }[type]();
  return { id: block.id, type, data };
}

/** What the field holds. A single empty paragraph is no text. */
export const blocksOf = (value) => value?.blocks ?? [];
export const valueOfBlocks = (blocks) =>
  !blocks.length || (blocks.length === 1 && blocks[0].type === "paragraph" && !blocks[0].data.text.length)
    ? undefined
    : { blocks };

/** All words, for one line. */
export const wordsOf = (value) =>
  blocksOf(value)
    .map((block) => linesOf(block).map(textOf).filter(Boolean).join(" "))
    .filter(Boolean)
    .join(" ")
    .replaceAll("\n", " ");

const linesText = (block) =>
  block.type === "image"
    ? ["A picture", ...linesOf(block).map(textOf)].join("\n")
    : block.type === "delimiter"
      ? "A line"
      : linesOf(block).map(textOf).join("\n");

/** Which blocks of two texts differ, as `{ id, name, change, before, after }` with words. `change` is new, removed or changed. */
export function compareTexts(before, after) {
  const [old, now] = [blocksOf(before), blocksOf(after)];
  const changes = [];
  now.forEach((block, index) => {
    const earlier = old.find(({ id }) => id === block.id);
    if (earlier && JSON.stringify(earlier) === JSON.stringify(block)) return;
    changes.push({
      id: block.id,
      name: `block ${index + 1}, ${blockName(block)}`,
      change: earlier ? "Changed" : "New",
      before: earlier ? linesText(earlier) : "",
      after: linesText(block),
      // The words can be the same, for example when a text became a heading or got bold.
      ...(earlier && blockName(earlier) !== blockName(block) && { was: blockName(earlier) }),
    });
  });
  old.forEach((block, index) => {
    if (now.some(({ id }) => id === block.id)) return;
    changes.push({
      id: block.id,
      name: `block ${index + 1} before, ${blockName(block)}`,
      change: "Removed",
      before: linesText(block),
      after: "",
    });
  });
  const kept = (list, other) => list.filter(({ id }) => other.some((one) => one.id === id)).map(({ id }) => id);
  const moved = kept(old, now).join() !== kept(now, old).join();
  return { changes, moved };
}

const MOST_WORDS = 600;
/**
 * The words of two texts beside each other, as `[{ text, is }]` for both. `is` is "removed" or "new" where they differ.
 * Very long texts are not compared word by word, because that takes the square of their length.
 */
export function compareWords(before, after) {
  const [old, now] = [before, after].map((text) => text.match(/\s+|[^\s]+/g) ?? []);
  if (old.length > MOST_WORDS || now.length > MOST_WORDS) return [[{ text: before }], [{ text: after }]];
  const best = Array.from({ length: old.length + 1 }, () => new Uint16Array(now.length + 1));
  for (let i = old.length - 1; i >= 0; i -= 1) {
    for (let j = now.length - 1; j >= 0; j -= 1) {
      best[i][j] = old[i] === now[j] ? best[i + 1][j + 1] + 1 : Math.max(best[i + 1][j], best[i][j + 1]);
    }
  }
  const sides = [[], []];
  const add = (side, text, is) => {
    const last = sides[side].at(-1);
    if (last && last.is === is) last.text += text;
    else sides[side].push({ text, ...(is && { is }) });
  };
  let [i, j] = [0, 0];
  while (i < old.length || j < now.length) {
    if (i < old.length && j < now.length && old[i] === now[j]) {
      add(0, old[i], undefined);
      add(1, now[j], undefined);
      i += 1;
      j += 1;
    } else if (j >= now.length || (i < old.length && best[i + 1][j] >= best[i][j + 1])) {
      add(0, old[i], "removed");
      i += 1;
    } else {
      add(1, now[j], "new");
      j += 1;
    }
  }
  return sides;
}
