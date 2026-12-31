// Runs Editor.js. It keeps the order of the blocks and the caret between them.
// Keys, pasting, formatting and undo are handled here, because its own ways store HTML or lose words.
import EditorJS from "@editorjs/editorjs";

import {
  blocksFromHtml,
  blocksFromJson,
  blocksFromText,
  choose,
  chosenIn,
  lengthIn,
  markEmpty,
  readPieces,
  writePieces,
} from "@/components/content/rich-text/dom";
import { makeTools, toolAt, toolsIn } from "@/components/content/rich-text/tools";
import {
  blockName,
  cut,
  emptyBlock,
  hasMark,
  linesOf,
  newId,
  setMark,
  textOf,
  tidy,
  turnInto,
  valueOfBlocks,
} from "@/lib/rich-text";

const MOST_STATES = 100;
/** Letters typed without a longer pause are one step for undo. */
const PAUSE = 800;
/** A third click may still follow for this long. The bar moves the text, so it would land on the bar. */
const CLICKS = 350;
const MARK_KEYS = { b: "bold", i: "italic", e: "code" };
/** What browsers call them. They have no word for code. */
const NEXT = { bold: "bold", italic: "italic", strike: "strikeThrough" };
const LOOKS = ["bold", "italic", "strike", "code", "link"];

// While one of its blocks is current, Editor.js acts on keys anywhere on the page, also in other fields.
// It leaves a key alone when an element around it has the class of an editor.
const isOutside = (event) => !event.target.closest?.(".codex-editor");
function shieldBefore(event) {
  if (!isOutside(event)) return;
  if (event.key === "Enter" && event.target === document.body) event.stopPropagation();
  else document.body.classList.add("codex-editor");
}
const shieldAfter = () => document.body.classList.remove("codex-editor");

/**
 * `on` hears `change(value)`, `view({ tools, undo, redo })`, `chosen(tool)`, `marked(selection)`, `menu(tool, name)`,
 * `link()`, `pasted(result)` and `say(text)`.
 */
export function startEngine({ holder, id, label, shape, blocks: first, on }) {
  let past = [];
  let future = [];
  let now = { blocks: first, text: "", when: 0, caret: null };
  let quiet = true;
  let dragging = false;
  let waiting;
  let over = false;
  let pressed = false;
  let unchosen = false;

  const tools = () => toolsIn(holder);
  const placeOf = (tool) => tools().indexOf(tool);
  const read = () =>
    tools()
      .map((tool) => tool.block())
      .filter(({ type, data }) => type !== "image" || data.media);
  const textNow = () => JSON.stringify(valueOfBlocks(read()) ?? null);
  const isUi = (node) => Boolean(node.closest?.("[data-ui]"));

  const editor = new EditorJS({
    holder,
    data: { blocks: structuredClone(first) },
    tools: makeTools(id, label),
    defaultBlock: "paragraph",
    inlineToolbar: false,
    minHeight: 0,
    logLevel: "ERROR",
    // The page takes only styles that carry its random value. A script that came with the page still has it.
    style: { nonce: document.querySelector("script[nonce]")?.nonce },
  });

  function caretNow() {
    const input = document.activeElement?.closest("[contenteditable=true], textarea");
    const tool = input && holder.contains(input) && toolAt(input);
    if (!tool) return null;
    return { id: tool.id, input: tool.inputs().indexOf(input), at: chosenIn(input)?.[0] ?? 0 };
  }
  function putCaret(caret) {
    const tool = caret && tools().find((tool) => tool.id === caret.id);
    const input = tool?.inputs()[Math.max(0, caret.input)];
    if (input) choose(input, Math.min(caret.at, lengthIn(input)));
    else tools().at(-1)?.focus(true);
  }

  /** `fresh` draws the buttons of a block again, although the block itself is the same. */
  function view(fresh = false) {
    const list = tools();
    list.forEach((tool, index) => tool.name(index + 1, list.length));
    on.view({ tools: list, undo: past.length > 0, redo: future.length > 0, fresh });
  }

  function changed() {
    if (quiet) return;
    const text = textNow();
    if (text !== now.text) {
      const caret = caretNow();
      const typing = Date.now() - now.when < PAUSE && caret && caret.id === now.caret?.id;
      if (!typing) past = [...past, now].slice(-MOST_STATES);
      future = [];
      now = { blocks: read(), text, when: Date.now(), caret };
      on.change(valueOfBlocks(now.blocks));
    }
    view();
  }
  /** Ends one step for undo, so the next change is a new one. */
  const step = () => (now = { ...now, when: 0 });

  async function draw(blocks, caret) {
    quiet = true;
    await editor.blocks.render({ blocks: structuredClone(blocks) });
    now = { ...now, text: textNow(), when: 0 };
    quiet = false;
    view();
    if (caret !== undefined) putCaret(caret);
  }
  async function travel(from, to) {
    if (!from.length || quiet) return;
    const leaving = now;
    to.push(now);
    now = from.pop();
    on.change(valueOfBlocks(now.blocks));
    await draw(now.blocks, now.caret ?? leaving.caret);
  }
  const undo = () => travel(past, future);
  const redo = () => travel(future, past);

  function insert({ type, data, id = newId() }, place, { replace = false, end = false } = {}) {
    editor.blocks.insert(type, data, {}, place, true, replace, id);
    const tool = tools()[place];
    step();
    changed();
    tool.focus(end);
    return tool;
  }
  const paragraph = (text = []) => ({ type: "paragraph", data: { text } });
  const isBlank = (tool) => tool.type === "paragraph" && !tool.text.textContent;

  /** Opens the list of blocks in an empty line, and makes one after `tool` when there is none. */
  function openAdd(tool) {
    const last = tool ?? tools().at(-1);
    const line = last && isBlank(last) ? last : insert(paragraph(), last ? placeOf(last) + 1 : 0);
    line.focus();
    on.menu(line, "add");
  }
  function add(tool, kind) {
    insert(emptyBlock(kind, shape), placeOf(tool), { replace: true });
  }
  function turn(tool, to) {
    const made = turnInto(tool.block(), to);
    insert(made, placeOf(tool), { replace: true, end: true });
    on.say(`The block is a ${blockName(made)} now.`);
  }
  function duplicate(tool) {
    const place = placeOf(tool);
    const { type, data } = tool.block();
    insert({ type, data }, place + 1);
    on.say(`Block ${place + 1} is there twice now.`);
  }
  function move(tool, by) {
    const from = placeOf(tool);
    const to = from + by;
    const count = tools().length;
    if (to < 0 || to >= count) return;
    const caret = caretNow();
    editor.blocks.move(to, from);
    step();
    changed();
    if (caret) putCaret(caret);
    on.say(`Block moved to place ${to + 1} of ${count}.`);
  }
  function remove(tool) {
    const place = placeOf(tool);
    const name = blockName(tool.block());
    quiet = true;
    editor.blocks.delete(place);
    quiet = false;
    step();
    changed();
    const list = tools();
    list[Math.max(0, place - 1)]?.focus(place > 0);
    on.say(
      `Block ${place + 1}, ${name}, is removed. ${list.length === 1 ? "1 block is" : `${list.length} blocks are`} left.`,
    );
  }

  function rewrite(input, pieces, from, to = from) {
    writePieces(input, pieces);
    choose(input, from, to);
    changed();
  }

  function look() {
    if (dragging) return;
    const { anchorNode } = window.getSelection();
    const element = anchorNode?.nodeType === Node.ELEMENT_NODE ? anchorNode : anchorNode?.parentElement;
    const input = element?.closest("[contenteditable=true]");
    const place = input && holder.contains(input) && chosenIn(input);
    // The field for a link takes the caret. What was chosen before stays the target.
    if (isUi(document.activeElement)) return;
    if (!place || place[0] === place[1]) return on.marked(null);
    const pieces = readPieces(input);
    const has = (mark) => hasMark(pieces, ...place, mark);
    on.marked({ tool: toolAt(input), input, place, ...Object.fromEntries(LOOKS.map((mark) => [mark, has(mark)])) });
  }
  function mark(input, [from, to], name, value) {
    step();
    rewrite(input, setMark(readPieces(input), from, to, name, value), from, to);
    look();
  }
  /** What a link would be set on: the chosen words, or the link around the caret. */
  function linkAt(marked) {
    const input = marked?.input ?? document.activeElement?.closest("[contenteditable=true]");
    if (!input || !holder.contains(input)) return null;
    let [from, to] = marked?.place ?? chosenIn(input) ?? [0, 0];
    const pieces = readPieces(input);
    let at = 0;
    let link = "";
    for (const piece of pieces) {
      const end = at + piece.text.length;
      if (piece.link && at <= from && end >= to) {
        link = piece.link;
        if (from === to) [from, to] = [at, end];
      }
      at = end;
    }
    return { tool: toolAt(input), input, place: [from, to], link };
  }
  function setLink({ input, place: [from, to] }, address) {
    step();
    const pieces = readPieces(input);
    if (from !== to) return rewrite(input, setMark(pieces, from, to, "link", address), from, to);
    if (!address) return choose(input, from);
    const text = [...cut(pieces, 0, from), { text: address, link: address }, ...cut(pieces, from)];
    rewrite(input, tidy(text), from + address.length);
  }

  const back = ({ input, place }) => choose(input, ...place);

  function setPicture(tool, media) {
    step();
    tool.media = media;
    changed();
    view(true);
    tool.focus();
  }
  /** `change` gets the cells and the row and column used last. It returns the new cells and where the caret goes. */
  function setTable(tool, change, headings = tool.headings) {
    step();
    tool.headings = headings;
    const cells = tool.cells();
    const at = tool.place() ?? [cells.length - 1, cells[0].length - 1];
    const [next, to] = change(cells, at);
    tool.draw(next);
    changed();
    view(true);
    if (to) choose(tool.cell(...to), 0);
  }

  /** Text from outside at the caret. Several blocks only where a block can end. */
  function put(result, input) {
    const { blocks } = result;
    if (!blocks.length) return;
    const tool = toolAt(input);
    const [from, to] = chosenIn(input) ?? [0, 0];
    const pieces = readPieces(input);
    const [head, tail] = [cut(pieces, 0, from), cut(pieces, to)];
    step();
    const whole = tool.type === "paragraph" || tool.type === "header";
    if (!whole || (blocks.length === 1 && blocks[0].type === "paragraph")) {
      const lines = blocks.flatMap(linesOf);
      const text = tidy(lines.flatMap((line, index) => (index ? [{ text: "\n" }, ...line] : line)));
      rewrite(input, tidy([...head, ...text, ...tail]), textOf(head).length + textOf(text).length);
      if (result.looks || result.pictures) on.pasted({ ...result, count: 1, tool });
      return;
    }
    quiet = true;
    let place = placeOf(tool);
    const rest = [...blocks];
    if (head.length) {
      writePieces(input, rest[0].type === "paragraph" ? tidy([...head, ...rest.shift().data.text]) : head);
      place += 1;
    } else editor.blocks.delete(place);
    if (rest.length) editor.blocks.insertMany(rest, place);
    if (!head.length && tools().length > place + rest.length && isBlank(tools().at(-1)) && !tail.length) {
      // Editor.js added an empty line when the only block went.
      editor.blocks.delete(tools().length - 1);
    }
    if (tail.length) editor.blocks.insert("paragraph", { text: tail }, {}, place + rest.length, false, false, newId());
    quiet = false;
    changed();
    const last = tools()[place + rest.length - 1];
    last?.focus(true);
    on.pasted({ ...result, count: blocks.length, tool: last });
  }
  function take(event, data) {
    const input = event.target.closest?.("[contenteditable=true]");
    if (!input || !holder.contains(input) || isUi(event.target)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    const own = data.getData("application/x-editor-js");
    const html = data.getData("text/html");
    const copied = own && blocksFromJson(own, shape);
    if (copied) return put({ blocks: copied }, input);
    if (html) return put(blocksFromHtml(html, shape), input);
    put({ blocks: blocksFromText(data.getData("text/plain"), shape) }, input);
  }
  const paste = (event) => take(event, event.clipboardData);
  function drop(event) {
    const at = document.caretPositionFromPoint?.(event.clientX, event.clientY);
    if (at && holder.contains(at.offsetNode)) window.getSelection().collapse(at.offsetNode, at.offset);
    take(event, event.dataTransfer);
  }

  /** Backspace at the start of a text, and Delete at its end. */
  function join(event, tool, input) {
    const [from, to] = chosenIn(input) ?? [];
    const back = event.key === "Backspace";
    if (from !== to || from !== (back ? 0 : textOf(readPieces(input)).length)) return false;
    const list = tools();
    const place = placeOf(tool);
    const other = list[place + (back ? -1 : 1)];
    if (!other) {
      if (back && tool.type === "header") turn(tool, { type: "paragraph" });
      return true;
    }
    const isText = (one) => one.type === "paragraph" || one.type === "header";
    step();
    if (back && isBlank(other)) {
      quiet = true;
      editor.blocks.delete(place - 1);
      quiet = false;
      changed();
      choose(input, 0);
    } else if (isBlank(tool) && (back || !isText(other))) {
      quiet = true;
      editor.blocks.delete(place);
      quiet = false;
      changed();
      other.focus(back);
    } else if (isText(other)) {
      const [upper, lower] = back ? [other, tool] : [tool, other];
      const [above, below] = [readPieces(upper.text), readPieces(lower.text)];
      quiet = true;
      editor.blocks.delete(placeOf(lower));
      quiet = false;
      rewrite(upper.text, tidy([...above, ...below]), textOf(above).length);
    } else other.focus(back);
    return true;
  }

  /** Enter in a block that has more than one part. Returns true when it was handled. */
  function enter(event, tool, input) {
    if (event.shiftKey && !event.ctrlKey) return false;
    const after = () => insert(paragraph(), placeOf(tool) + 1);
    if (event.ctrlKey || event.metaKey) after();
    else if (tool.type === "quote" && input === tool.text) choose(tool.caption, 0);
    else if (tool.type === "quote" || tool.type === "image") after();
    else if (tool.type === "table") {
      const [row, column] = tool.place();
      const below = tool.cell(row + 1, column);
      if (below) choose(below, 0);
      else after();
    } else return false;
    return true;
  }

  function press(event) {
    if (isUi(event.target) || event.isComposing) return;
    const tool = toolAt(event.target);
    if (!tool) return;
    const input = event.target.closest("[contenteditable=true]");
    const command = event.ctrlKey || event.metaKey;
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    let done = true;
    if (command && key === "z") (event.shiftKey ? redo : undo)();
    else if (command && key === "y") redo();
    else if (command && key === ".") on.menu(tool, "block");
    else if (event.altKey && !command && ["ArrowUp", "ArrowDown"].includes(key)) move(tool, key === "ArrowUp" ? -1 : 1);
    else if (key === "/" && !command && input && isBlank(tool)) on.menu(tool, "add");
    else if (command && input && key === "k") on.link();
    else if (command && input && (key in MARK_KEYS || (event.shiftKey && key === "x"))) {
      const place = chosenIn(input);
      const name = MARK_KEYS[key] ?? "strike";
      if (place && place[0] !== place[1]) mark(input, place, name, !hasMark(readPieces(input), ...place, name));
      // Without chosen words it counts for what is typed next, which only the browser can remember.
      else if (place && NEXT[name]) document.execCommand(NEXT[name]);
    } else if (command && key === "u") done = true;
    else if (input && tool.type === "list") {
      const result = tool.press(event, input);
      if (result === "leave") {
        const { items } = tool.read();
        const empty = items.length === 1 && !items[0].content.length && !items[0].items.length;
        insert(paragraph(), placeOf(tool) + (empty ? 0 : 1), { replace: empty });
      } else if (result) changed();
      done = Boolean(result);
    } else if (key === "Enter") done = enter(event, tool, input);
    else if (
      ["Backspace", "Delete"].includes(key) &&
      !command &&
      input &&
      input === tool.text &&
      tool.type !== "quote"
    ) {
      done = join(event, tool, input);
    } else done = false;
    if (!done) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }

  /** Keyboards of phones name no key, only the text that is about to come. */
  function about(event) {
    if (isUi(event.target) || event.data !== "/" || !event.cancelable) return;
    const tool = toolAt(event.target);
    if (!tool || !isBlank(tool)) return;
    event.preventDefault();
    on.menu(tool, "add");
  }

  /** While the blocks are drawn again, nothing has the focus. The browser would undo what was typed in other fields. */
  function between(event) {
    const undoes = (event.ctrlKey || event.metaKey) && ["z", "y"].includes(event.key.toLowerCase());
    if (quiet && undoes && event.target === document.body) event.preventDefault();
  }

  function focused({ target }) {
    const tool = toolAt(target);
    if (!tool) return;
    if (tool.type === "table" && !isUi(target)) tool.used = target;
    on.chosen(tool);
  }
  function blurred({ relatedTarget }) {
    // A tap on a button gives no target on some phones. Then the block stays chosen.
    if (!relatedTarget || holder.contains(relatedTarget)) return;
    // On phones a row of buttons goes away, and everything below moves up. The click has to arrive first.
    if (pressed) unchosen = true;
    else leave();
  }
  function leave() {
    on.chosen(null);
    // Ticking a box elsewhere leaves the chosen words chosen, so no other event takes the bar away.
    on.marked(null);
  }
  const pushed = () => (pressed = true);
  function lift() {
    pressed = false;
    if (!unchosen) return;
    unchosen = false;
    setTimeout(() => !over && !holder.contains(document.activeElement) && leave());
  }
  function typed({ target }) {
    if (isUi(target)) return;
    if (target.isContentEditable) markEmpty(target);
    if (target.nodeName === "TEXTAREA") toolAt(target).fit();
    changed();
  }
  function hold({ target }) {
    clearTimeout(waiting);
    dragging = !isUi(target);
  }
  function release({ pointerType }) {
    if (!dragging) return;
    clearTimeout(waiting);
    waiting = setTimeout(
      () => {
        dragging = false;
        look();
      },
      pointerType === "mouse" ? CLICKS : 0,
    );
  }
  const observer = new MutationObserver((records) => {
    const own = records.some(({ target }) => !isUi(target.nodeType === Node.TEXT_NODE ? target.parentElement : target));
    if (own) changed();
  });

  const listeners = [
    [holder, "keydown", press, true],
    [holder, "beforeinput", about, true],
    [holder, "paste", paste, true],
    [holder, "drop", drop, true],
    [holder, "input", typed],
    [holder, "focusin", focused],
    [holder, "focusout", blurred],
    [holder, "pointerdown", hold],
    [document, "mousedown", pushed, true],
    [document, "mouseup", lift, true],
    [document, "pointerup", release],
    [document, "pointercancel", release],
    [document, "selectionchange", look],
    [window, "keydown", between, true],
    [window, "keydown", shieldBefore, true],
    [document.documentElement, "keydown", shieldAfter, true],
  ];

  const ready = editor.isReady.then(() => {
    if (over) return;
    now.text = textNow();
    for (const [target, ...listener] of listeners) target.addEventListener(...listener);
    observer.observe(holder, { childList: true, characterData: true, subtree: true });
    quiet = false;
    view();
  });

  return {
    ready,
    undo,
    redo,
    add,
    openAdd,
    turn,
    duplicate,
    move,
    remove,
    mark,
    linkAt,
    setLink,
    back,
    setPicture,
    setTable,
    /** Another value from outside, for example one that was just loaded. */
    replace(blocks) {
      past = [];
      future = [];
      now = { blocks, text: "", when: 0, caret: null };
      return draw(blocks);
    },
    stop() {
      over = true;
      observer.disconnect();
      clearTimeout(waiting);
      for (const [target, ...listener] of listeners) target.removeEventListener(...listener);
      shieldAfter();
      // It can only be taken away once it has started.
      editor.isReady.then(() => editor.destroy()).catch(() => {});
    },
  };
}
