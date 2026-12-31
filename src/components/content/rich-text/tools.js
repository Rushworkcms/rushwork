// The blocks for Editor.js. It keeps their order and the caret. What each one shows and what it stores is decided here.
import { choose, chosenIn, lengthIn, piecesFrom, readPieces, writePieces } from "@/components/content/rich-text/dom";
import { blockName, cut, DEEPEST_LIST, textOf, tidy } from "@/lib/rich-text";

const toolOf = new WeakMap();
let made = 0;
/** The block that an element belongs to. */
export const toolAt = (node) => toolOf.get(node?.closest?.("[data-block]"));
export const toolsIn = (host) => [...host.querySelectorAll("[data-block]")].map((element) => toolOf.get(element));

function make(tag, className, attributes = {}) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  return element;
}

/** A place that the page fills with its own buttons and menus. Editor.js must not see what happens in there. */
function slot(className) {
  const element = make("div", className, { "data-ui": "", "data-mutation-free": "true", contenteditable: "false" });
  for (const type of ["keydown", "keyup", "beforeinput", "input", "paste", "cut", "copy", "mousedown", "mouseup"]) {
    element.addEventListener(type, (event) => event.stopPropagation());
  }
  return element;
}

const writable = (tag, className, label, pieces) => {
  const element = make(tag, className, { contenteditable: "true", role: "textbox", "aria-multiline": "true" });
  element.setAttribute("aria-label", label);
  writePieces(element, pieces);
  return element;
};
const piecesOf = (given) => (typeof given === "string" ? piecesFrom(given) : (given ?? []));

/** `id` is that of the field. Each block gets `<id>/<block>`, so a problem can lead there. */
export function makeTools(id, label) {
  class Block {
    static isReadOnlySupported = true;
    static pasteConfig = false;
    static toolbox = false;

    constructor({ data, block }) {
      this.api = block;
      this.data = data;
      // An undo draws all blocks again with the IDs they had, so the page tells them apart by this.
      this.key = made += 1;
    }
    get id() {
      return this.api.id;
    }
    render() {
      this.element = make("div", "rt-block", {
        role: "group",
        tabindex: "-1",
        "data-block": "",
        id: `${id}/${this.id}`,
      });
      this.tools = slot("rt-tools");
      this.before = slot("rt-before");
      this.body = make("div", "rt-body");
      this.after = slot("rt-after");
      this.fill(this.body);
      this.element.append(this.tools, this.before, this.body, this.after);
      toolOf.set(this.element, this);
      return this.element;
    }
    save() {
      return this.read();
    }
    get type() {
      return this.constructor.type;
    }
    block() {
      return { id: this.id, type: this.type, data: this.read() };
    }
    /** `place` counts from 1. */
    name(place, count) {
      this.element.setAttribute("aria-label", `Block ${place} of ${count}, ${blockName(this.block())}`);
    }
    inputs() {
      return [...this.body.querySelectorAll("[contenteditable], textarea, input:not([type=checkbox])")];
    }
    focus(end) {
      const input = this.inputs().at(end ? -1 : 0);
      if (input) choose(input, end ? lengthIn(input) : 0);
      else this.element.focus();
    }
  }

  class Paragraph extends Block {
    static type = "paragraph";
    fill(body) {
      this.text = writable("p", "rt-text", label, piecesOf(this.data.text));
      this.text.dataset.placeholder = "Write, or type / to add a block";
      body.append(this.text);
    }
    read() {
      return { text: readPieces(this.text) };
    }
  }

  class Header extends Block {
    static type = "header";
    fill(body) {
      const { level = 2, text } = this.data;
      this.level = level;
      // One step lower on the page, because the name of the entry is its first heading.
      this.text = writable("div", `rt-text rt-heading-${level}`, `Heading ${level}`, piecesOf(text));
      this.text.dataset.placeholder = `Heading ${level}`;
      body.append(this.text);
    }
    read() {
      return { text: readPieces(this.text), level: this.level };
    }
  }

  class List extends Block {
    static type = "list";
    static enableLineBreaks = true;
    fill(body) {
      this.style = this.data.style ?? "unordered";
      this.meta = this.data.meta;
      const list = this.list(this.data.items ?? [], this.style);
      if (this.meta?.start) list.start = this.meta.start;
      body.append(list);
    }
    list(items, style) {
      const list = make(style === "ordered" ? "ol" : "ul", `rt-list rt-${style}`);
      list.dataset.style = style;
      list.append(...items.map((item) => this.item(item, style)));
      return list;
    }
    item({ content, meta, style: below, items = [] }, style) {
      const row = make("li");
      const line = make("div", "rt-item");
      if (style === "checklist") {
        const box = make("input", "", { type: "checkbox", "aria-label": "Done" });
        box.checked = meta?.checked ?? false;
        line.append(box);
      }
      line.append(writable("div", "rt-text", "Item of the list", content));
      row.append(line);
      if (items.length) row.append(this.list(items, below ?? style));
      return row;
    }
    read() {
      const items = (list) =>
        [...list.children].map((row) => {
          const [line, below] = row.children;
          const inner = below?.childElementCount ? below : null;
          return {
            content: readPieces(line.lastElementChild),
            ...(list.dataset.style === "checklist" && { meta: { checked: line.firstElementChild.checked } }),
            ...(inner && inner.dataset.style !== list.dataset.style && { style: inner.dataset.style }),
            items: inner ? items(inner) : [],
          };
        });
      return { style: this.style, ...(this.meta && { meta: this.meta }), items: items(this.body.firstElementChild) };
    }
    depth(row) {
      let depth = 0;
      for (let list = row.parentElement; this.body.contains(list) && list !== this.body; list = list.parentElement) {
        if (list.dataset.style) depth += 1;
      }
      return depth;
    }
    deepest(row) {
      const inner = [...row.querySelectorAll("li")].map((one) => this.depth(one));
      return Math.max(this.depth(row), ...inner);
    }
    /** Puts an item below the one before it. */
    moveIn(row) {
      const before = row.previousElementSibling;
      if (!before || this.deepest(row) >= DEEPEST_LIST) return false;
      let list = before.children[1];
      if (!list) before.append((list = this.list([], row.parentElement.dataset.style)));
      this.adopt(list, row);
      return true;
    }
    /** Puts an item after the one that holds it. Those that followed it come along. */
    moveOut(row) {
      const holder = row.parentElement.closest("li");
      if (!holder || !this.body.contains(holder)) return false;
      const list = row.parentElement;
      const following = [...list.children].slice([...list.children].indexOf(row) + 1);
      if (following.length) {
        let below = row.children[1];
        if (!below) row.append((below = this.list([], list.dataset.style)));
        below.append(...following);
      }
      this.adopt(holder.parentElement, row, holder.nextElementSibling);
      if (!list.childElementCount) list.remove();
      return true;
    }
    adopt(list, row, before = null) {
      const has = row.firstElementChild.querySelector("input");
      if (list.dataset.style === "checklist" && !has) {
        row.firstElementChild.prepend(make("input", "", { type: "checkbox", "aria-label": "Done" }));
      } else if (list.dataset.style !== "checklist") has?.remove();
      list.insertBefore(row, before);
    }
    /**
     * Enter, Backspace and the keys for levels inside of a list.
     * Returns true when it is done, and "leave" when the writer leaves the list here.
     */
    press(event, input) {
      const row = input.closest("li");
      const [from, to] = chosenIn(input) ?? [0, 0];
      const pieces = readPieces(input);
      const length = textOf(pieces).length;
      const focus = (at) => choose(input, at);
      if ((event.ctrlKey || event.metaKey) && ["[", "]"].includes(event.key)) {
        if (event.key === "]" ? this.moveIn(row) : this.moveOut(row)) focus(from);
        return true;
      }
      if (event.key === "Enter" && !event.shiftKey) {
        if (!length && !row.children[1]) {
          if (this.moveOut(row)) {
            focus(0);
            return true;
          }
          if (!row.nextElementSibling) {
            if (row.previousElementSibling) row.remove();
            return "leave";
          }
        }
        writePieces(input, cut(pieces, 0, from));
        const next = this.item({ content: cut(pieces, to) }, row.parentElement.dataset.style);
        if (row.children[1]) next.append(row.children[1]);
        row.after(next);
        choose(next.querySelector("[contenteditable]"), 0);
        return true;
      }
      if (event.key === "Backspace" && from === 0 && to === 0) {
        if (this.moveOut(row)) {
          focus(0);
          return true;
        }
        const all = [...this.body.querySelectorAll("[contenteditable]")];
        const before = all[all.indexOf(input) - 1];
        if (!before) return length || all.length > 1 ? false : "leave";
        const mine = readPieces(before);
        writePieces(before, tidy([...mine, ...pieces]));
        if (row.children[1]) {
          const target = before.closest("li");
          if (target.children[1]) target.children[1].append(...row.children[1].children);
          else target.append(row.children[1]);
        }
        row.remove();
        choose(before, textOf(mine).length);
        return true;
      }
      return false;
    }
  }

  class Quote extends Block {
    static type = "quote";
    static enableLineBreaks = true;
    fill(body) {
      const frame = make("div", "rt-quote");
      this.text = writable("p", "rt-text", "Quote", piecesOf(this.data.text));
      this.text.dataset.placeholder = "What was said";
      this.caption = writable("p", "rt-text rt-caption", "Source of the quote", piecesOf(this.data.caption));
      this.caption.dataset.placeholder = "Who said it, optional";
      frame.append(this.text, this.caption);
      body.append(frame);
    }
    read() {
      return { text: readPieces(this.text), caption: readPieces(this.caption) };
    }
  }

  class Picture extends Block {
    static type = "image";
    static enableLineBreaks = true;
    fill(body) {
      this.media = this.data.media ?? null;
      // The page draws the picture here, and the choice from Media.
      this.picture = slot("rt-picture");
      this.caption = writable("p", "rt-text rt-caption", "Caption", piecesOf(this.data.caption));
      this.caption.dataset.placeholder = "Caption, optional";
      body.append(this.picture, this.caption);
    }
    read() {
      return { media: this.media, caption: readPieces(this.caption) };
    }
  }

  class Table extends Block {
    static type = "table";
    static enableLineBreaks = true;
    fill(body) {
      this.headings = this.data.withHeadings ?? false;
      this.table = make("table", "rt-table");
      this.draw(this.data.content ?? [[[]]]);
      body.append(this.table);
    }
    draw(content) {
      const rows = content.map((row, line) => {
        const heading = this.headings && line === 0;
        const element = make("tr");
        for (const [column, pieces] of row.entries()) {
          const cell = make(heading ? "th" : "td", "", heading ? { scope: "col" } : {});
          const name = heading ? `Heading of column ${column + 1}` : `Row ${line + 1}, column ${column + 1}`;
          cell.append(writable("div", "rt-text", name, pieces));
          element.append(cell);
        }
        return element;
      });
      this.table.replaceChildren(...rows);
    }
    cells() {
      return [...this.table.rows].map((row) => [...row.cells].map((cell) => readPieces(cell.firstElementChild)));
    }
    /** Row and column of the cell that was used last. */
    place() {
      const cell = this.used?.closest("th, td");
      return cell && this.table.contains(cell) ? [cell.parentElement.rowIndex, cell.cellIndex] : null;
    }
    cell(row, column) {
      return this.table.rows[row]?.cells[column]?.firstElementChild;
    }
    read() {
      return { withHeadings: this.headings, content: this.cells() };
    }
  }

  class Code extends Block {
    static type = "code";
    static enableLineBreaks = true;
    fill(body) {
      this.language = this.data.language ?? "";
      this.text = make("textarea", "rt-code", { "aria-label": "Code", spellcheck: "false", autocapitalize: "none" });
      this.text.maxLength = 20_000;
      this.text.value = this.data.code ?? "";
      this.fit();
      body.append(this.text);
    }
    fit() {
      this.text.rows = Math.max(3, this.text.value.split("\n").length);
    }
    read() {
      return { code: this.text.value, ...(this.language && { language: this.language }) };
    }
  }

  class Delimiter extends Block {
    static type = "delimiter";
    static contentless = true;
    fill(body) {
      body.append(make("hr"));
    }
    read() {
      return {};
    }
  }

  return Object.fromEntries(
    [Paragraph, Header, List, Quote, Picture, Table, Code, Delimiter].map((tool) => [
      tool.type,
      { class: tool, inlineToolbar: false },
    ]),
  );
}
