// Between pieces of text and what the browser shows. HTML is never read from a value and never written into one.
import {
  allowedBlocks,
  cut,
  isLink,
  largestHeading,
  MOST_BLOCKS,
  newId,
  refusedBlock,
  tidy,
  turnInto,
} from "@/lib/rich-text";

const TAGS = { bold: "b", italic: "i", strike: "s", code: "code" };
const MARK_OF = {
  B: "bold",
  STRONG: "bold",
  I: "italic",
  EM: "italic",
  S: "strike",
  STRIKE: "strike",
  DEL: "strike",
  CODE: "code",
  KBD: "code",
  SAMP: "code",
};
const SKIPPED = ["SCRIPT", "STYLE", "TEMPLATE", "NOSCRIPT", "IFRAME", "OBJECT", "SVG", "TITLE", "HEAD", "BUTTON"];

/** Fills an element with pieces. Text goes in as text, so `<` is only a sign. */
export function writePieces(element, pieces) {
  element.replaceChildren(
    ...pieces.map((piece) => {
      const inner = document.createDocumentFragment();
      piece.text.split("\n").forEach((line, index) => {
        if (index) inner.append(document.createElement("br"));
        if (line) inner.append(line);
      });
      let node = inner;
      for (const [mark, tag] of Object.entries(TAGS)) {
        if (!piece[mark]) continue;
        const around = document.createElement(tag);
        around.append(node);
        node = around;
      }
      if (piece.link && isLink(piece.link)) {
        const link = document.createElement("a");
        link.setAttribute("href", piece.link);
        link.append(node);
        node = link;
      }
      return node;
    }),
  );
  // Browsers show a break at the very end only when something follows it.
  if (pieces.at(-1)?.text.endsWith("\n")) element.append(document.createElement("br"));
  markEmpty(element);
}

export const markEmpty = (element) => element.toggleAttribute("data-blank", !element.textContent);

function marksOf(node, marks) {
  const next = { ...marks };
  const mark = MARK_OF[node.nodeName];
  const style = node.getAttribute("style") ?? "";
  // Programs for documents write bold as a style, and wrap whole texts in a bold tag that is not bold.
  if (mark && !(mark === "bold" && /font-weight:\s*(normal|[1-5]00)/i.test(style))) next[mark] = true;
  else if (/font-weight:\s*(normal|[1-5]00)/i.test(style)) delete next.bold;
  if (/font-weight:\s*(bold|[6-9]00)/i.test(style)) next.bold = true;
  if (/font-style:\s*italic/i.test(style)) next.italic = true;
  if (/text-decoration[^;]*line-through/i.test(style)) next.strike = true;
  const href = node.nodeName === "A" && node.getAttribute("href")?.trim();
  if (href && isLink(href)) next.link = href;
  return next;
}

/** The pieces that an element shows. */
export function readPieces(element) {
  const pieces = [];
  (function walk(parent, marks) {
    for (const node of parent.childNodes) {
      if (node.nodeType === Node.TEXT_NODE) pieces.push({ text: node.data, ...marks });
      else if (node.nodeName === "BR") pieces.push({ text: "\n", ...marks });
      else if (node.nodeType === Node.ELEMENT_NODE) walk(node, marksOf(node, marks));
    }
  })(element, {});
  const last = pieces.at(-1);
  // The browser keeps one break at the end that nobody typed.
  if (last?.text === "\n") pieces.pop();
  return tidy(pieces.map((piece) => ({ ...piece, text: piece.text.replaceAll("\u00a0", " ") })));
}

/** Pieces from the HTML that Editor.js hands over when Enter splits a text. The parser runs nothing. */
export const piecesFrom = (html) => readPieces(new DOMParser().parseFromString(html, "text/html").body);

const lengthOf = (node) =>
  node.nodeType === Node.TEXT_NODE
    ? node.data.length
    : node.nodeName === "BR"
      ? 1
      : [...node.childNodes].reduce((sum, child) => sum + lengthOf(child), 0);

function placeIn(element, node, offset) {
  if (node === element || node.nodeType !== Node.TEXT_NODE) {
    let at = [...node.childNodes].slice(0, offset).reduce((sum, child) => sum + lengthOf(child), 0);
    if (node !== element) at += placeIn(element, node.parentNode, [...node.parentNode.childNodes].indexOf(node));
    return at;
  }
  return offset + placeIn(element, node.parentNode, [...node.parentNode.childNodes].indexOf(node));
}

/** What is chosen inside of an element, as `[from, to]` in characters, or nothing when it is elsewhere. */
export function chosenIn(element) {
  const selection = window.getSelection();
  if (!selection.rangeCount) return null;
  const range = selection.getRangeAt(0);
  if (!element.contains(range.startContainer) || !element.contains(range.endContainer)) return null;
  return [
    placeIn(element, range.startContainer, range.startOffset),
    placeIn(element, range.endContainer, range.endOffset),
  ];
}

function nodeAt(element, wanted) {
  let left = wanted;
  const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
  while (walker.nextNode()) {
    const node = walker.currentNode;
    if (node.nodeType === Node.TEXT_NODE) {
      if (left <= node.data.length) return [node, left];
      left -= node.data.length;
    } else if (node.nodeName === "BR") {
      const place = [...node.parentNode.childNodes].indexOf(node);
      if (!left) return [node.parentNode, place];
      left -= 1;
      if (!left && node.nextSibling?.nodeType !== Node.TEXT_NODE) return [node.parentNode, place + 1];
    }
  }
  return [element, element.childNodes.length];
}

/** Puts the caret, or a choice, into an element. */
export function choose(element, from, to = from) {
  element.focus({ preventScroll: true });
  if (["TEXTAREA", "INPUT"].includes(element.nodeName)) return;
  const range = document.createRange();
  range.setStart(...nodeAt(element, from));
  range.setEnd(...nodeAt(element, to));
  const selection = window.getSelection();
  selection.removeAllRanges();
  selection.addRange(range);
}
export const lengthIn = (element) => lengthOf(element);

const trim = (pieces) => {
  const text = pieces.map((piece) => piece.text).join("");
  return cut(pieces, text.length - text.trimStart().length, text.trimEnd().length);
};

function listFrom(element, depth = 1) {
  const items = [];
  for (const node of element.children) {
    if (["UL", "OL"].includes(node.nodeName)) {
      // Some programs put the inner list beside its item, not into it.
      const inner = listFrom(node, depth + 1);
      if (items.length && depth < 4) items.at(-1).items.push(...inner);
      else items.push(...inner);
      continue;
    }
    if (node.nodeName !== "LI") continue;
    const own = node.cloneNode(true);
    for (const list of own.querySelectorAll("ul, ol")) list.remove();
    const below = [...node.children].filter(({ nodeName }) => ["UL", "OL"].includes(nodeName));
    const inner = below.flatMap((list) => listFrom(list, depth + 1));
    items.push({ content: trim(squeeze(readPieces(own))), items: depth < 4 ? inner : [] });
    if (depth >= 4) items.push(...inner);
  }
  return items;
}

const squeeze = (pieces) => pieces.map((piece) => ({ ...piece, text: piece.text.replace(/[ \t\n\r]+/g, " ") }));

const LINES =
  "P,DIV,SECTION,ARTICLE,MAIN,HEADER,FOOTER,ASIDE,LI,DL,DT,DD,FIGURE,FIGCAPTION,ADDRESS,FORM,FIELDSET,NAV".split(",");

/** Blocks from a paste. Returns `{ blocks, looks, pictures }` with what was left out. Nothing in it runs or loads. */
export function blocksFromHtml(html, shape) {
  const page = new DOMParser().parseFromString(html, "text/html");
  const left = { looks: false, pictures: 0 };
  const blocks = [];
  let line = [];
  const add = (type, data) => blocks.push({ id: newId(), type, data });
  function flush() {
    const text = trim(tidy(line));
    line = [];
    if (text.length) add("paragraph", { text });
  }
  (function walk(parent, marks) {
    for (const node of parent.childNodes) {
      if (node.nodeType === Node.TEXT_NODE) {
        const text = node.data.replace(/[ \t\n\r\u00a0]+/g, " ");
        // Spaces between two blocks belong to neither.
        if (text !== " " || line.length) line.push({ text, ...marks });
        continue;
      }
      const name = node.nodeName;
      if (node.nodeType !== Node.ELEMENT_NODE || SKIPPED.includes(name)) continue;
      if (/color|font-(size|family)|background/i.test(node.getAttribute("style") ?? "") || name === "FONT") {
        left.looks = true;
      }
      if (name === "BR") line.push({ text: "\n", ...marks });
      else if (["IMG", "PICTURE", "VIDEO"].includes(name)) left.pictures += 1;
      else if (/^H[1-6]$/.test(name)) {
        flush();
        const text = trim(squeeze(readPieces(node)));
        const level = Math.min(4, Math.max(largestHeading(shape), Number(name[1])));
        if (text.length) add("header", { text, level });
      } else if (["UL", "OL"].includes(name)) {
        flush();
        const items = listFrom(node);
        left.pictures += node.querySelectorAll("img").length;
        if (items.length) add("list", { style: name === "UL" ? "unordered" : "ordered", items });
      } else if (name === "BLOCKQUOTE") {
        flush();
        const text = trim(readPieces(node));
        if (text.length) add("quote", { text, caption: [] });
      } else if (name === "PRE") {
        flush();
        if (node.textContent) add("code", { code: node.textContent.slice(0, 20_000) });
      } else if (name === "TABLE") {
        flush();
        const rows = [...node.rows].slice(0, 100);
        const width = Math.min(12, Math.max(0, ...rows.map(({ cells }) => cells.length)));
        const cell = (one) => (one ? trim(squeeze(readPieces(one))) : []);
        const content = rows.map(({ cells }) => Array.from({ length: width }, (_, index) => cell(cells[index])));
        if (width) add("table", { withHeadings: node.querySelector("th") !== null, content });
      } else if (name === "HR") {
        flush();
        add("delimiter", {});
      } else if (LINES.includes(name)) {
        flush();
        walk(node, marksOf(node, marks));
        flush();
      } else walk(node, marksOf(node, marks));
    }
  })(page.body, {});
  flush();
  return { ...left, blocks: fitting(blocks, shape) };
}

/** Blocks from text without formatting. An empty line starts a new one. */
export const blocksFromText = (text, shape) =>
  fitting(
    text
      .replaceAll("\r\n", "\n")
      .split(/\n{2,}/)
      .map((part) => part.replace(/^\n+|\n+$/g, ""))
      .filter((part) => part.trim())
      .map((part) => ({ id: newId(), type: "paragraph", data: { text: [{ text: part }] } })),
    shape,
  );

/** Blocks copied from another text of the Studio. They come from the clipboard, so each part is looked at again. */
export function blocksFromJson(json, shape) {
  try {
    const given = JSON.parse(json);
    const pieces = (list) => tidy(list.map((piece) => ({ ...piece, text: String(piece.text) })));
    const items = (list, depth) =>
      depth > 4
        ? []
        : list.map(({ content, meta, items: below = [] }) => ({
            content: pieces(content),
            ...(meta?.checked !== undefined && { meta: { checked: Boolean(meta.checked) } }),
            items: items(below, depth + 1),
          }));
    const read = {
      paragraph: ({ text }) => ({ text: pieces(text) }),
      header: ({ text, level }) => ({ text: pieces(text), level: [2, 3, 4].includes(level) ? level : 2 }),
      list: ({ style, items: list }) => ({
        style: ["unordered", "ordered", "checklist"].includes(style) ? style : "unordered",
        items: items(list, 1),
      }),
      quote: ({ text, caption }) => ({ text: pieces(text), caption: pieces(caption ?? []) }),
      image: ({ media, caption }) => ({ media: String(media), caption: pieces(caption ?? []) }),
      table: ({ withHeadings, content }) => ({
        withHeadings: Boolean(withHeadings),
        content: content.map((row) => row.map(pieces)),
      }),
      code: ({ code, language }) => ({ code: String(code), ...(language && { language: String(language) }) }),
      delimiter: () => ({}),
    };
    const blocks = given.map(({ tool, data }) => ({ id: newId(), type: tool, data: read[tool](data) }));
    return fitting(blocks, shape);
  } catch {
    return null;
  }
}

/** What this field does not allow becomes plain text, so no word is lost. */
const fitting = (blocks, shape) =>
  blocks
    .map((block) => {
      if (!refusedBlock(block, shape)) return block;
      if (block.type === "header" && allowedBlocks(shape).includes("header")) {
        return { ...block, data: { ...block.data, level: largestHeading(shape) } };
      }
      return turnInto(block, { type: "paragraph" });
    })
    .slice(0, MOST_BLOCKS);
