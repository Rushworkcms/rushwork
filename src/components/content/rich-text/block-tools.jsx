"use client";

import { useEffect, useRef, useState } from "react";
import {
  ArrowDownIcon,
  ArrowUpIcon,
  CodeBlockIcon,
  CodeIcon,
  CopyIcon,
  DotsSixVerticalIcon,
  DotsThreeIcon,
  ImageIcon,
  LinkSimpleIcon,
  ListBulletsIcon,
  ListChecksIcon,
  ListNumbersIcon,
  MagnifyingGlassIcon,
  MinusIcon,
  PlusIcon,
  QuotesIcon,
  TableIcon,
  TextBIcon,
  TextHFourIcon,
  TextHThreeIcon,
  TextHTwoIcon,
  TextItalicIcon,
  TextStrikethroughIcon,
  TextTIcon,
  TrashIcon,
  WarningIcon,
  XCircleIcon,
} from "@phosphor-icons/react";

import { Picker } from "@/components/content/media-field";
import { PictureFrame, useMedia } from "@/components/content/rich-text/show-text";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Field } from "@/components/ui/field";
import { cn } from "@/lib/cn";
import {
  allowedBlocks,
  blockName,
  isLink,
  largestHeading,
  offeredBlocks,
  refusedBlock,
  WRONG_LINK,
} from "@/lib/rich-text";
import { problemText } from "@/lib/shapes";

const ICONS = {
  text: TextTIcon,
  header: TextHTwoIcon,
  dots: ListBulletsIcon,
  numbers: ListNumbersIcon,
  checklist: ListChecksIcon,
  quote: QuotesIcon,
  image: ImageIcon,
  table: TableIcon,
  code: CodeBlockIcon,
  delimiter: MinusIcon,
};
const TURN = [
  ["Text", TextTIcon, { type: "paragraph" }],
  ["Heading 2", TextHTwoIcon, { type: "header", level: 2 }],
  ["Heading 3", TextHThreeIcon, { type: "header", level: 3 }],
  ["Heading 4", TextHFourIcon, { type: "header", level: 4 }],
  ["Dots", ListBulletsIcon, { type: "list", style: "unordered" }],
  ["Numbers", ListNumbersIcon, { type: "list", style: "ordered" }],
  ["Checklist", ListChecksIcon, { type: "list", style: "checklist" }],
  ["Quote", QuotesIcon, { type: "quote" }],
];
const MENU =
  "absolute top-10 -left-18 z-10 w-74 rounded-md border bg-background p-2 text-sm @max-[519px]/writing:static @max-[519px]/writing:mt-1.5 @max-[519px]/writing:w-auto";
const ITEM =
  "flex min-h-9 w-full items-center gap-3 rounded-md px-2 text-left hover:bg-subtle max-md:min-h-11 pointer-coarse:min-h-11";
const TOOL = "hover:bg-selected aria-expanded:bg-selected aria-expanded:text-foreground";

function Item({ icon: Icon, name, danger, ...props }) {
  return (
    <button type="button" data-item="" className={cn(ITEM, danger && "text-danger")} {...props}>
      <Icon size={16} aria-hidden="true" className={cn("shrink-0", !danger && "text-muted")} />
      {name}
    </button>
  );
}

/** The bar with "Save draft" stays at the top of the window and covers this much. */
const SAVE_BAR = 57;

/**
 * Arrows go through the entries, Escape closes, and so does a click anywhere else.
 * It opens upwards where the window ends too soon. Below the end of the page it would move the sidebar.
 */
function Menu({ label, onClose, children }) {
  const menu = useRef(null);
  useEffect(() => {
    const inside = ({ target }) => menu.current?.parentElement.closest("[data-block]")?.contains(target);
    const away = (event) => !inside(event) && onClose(false);
    document.addEventListener("pointerdown", away, true);
    return () => document.removeEventListener("pointerdown", away, true);
  }, [onClose]);
  useEffect(() => {
    const box = menu.current;
    const { bottom, height } = box.getBoundingClientRect();
    const above = box.offsetParent.getBoundingClientRect().top - SAVE_BAR;
    if (bottom > window.innerHeight && height < above && getComputedStyle(box).position === "absolute") {
      // It keeps its height, so the search field stays where it is while the list gets shorter.
      Object.assign(box.style, { top: "auto", bottom: "100%", minHeight: `${height}px` });
    } else box.scrollIntoView({ block: "nearest" });
    box.querySelector("input, [data-item]").focus({ preventScroll: true });
  }, []);

  function press(event) {
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      event.stopPropagation();
      return onClose(true);
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const items = [...menu.current.querySelectorAll("input, [data-item]")];
    items[(items.indexOf(document.activeElement) + step + items.length) % items.length].focus();
  }
  return (
    <div ref={menu} role="group" aria-label={label} onKeyDown={press} className={MENU}>
      {children}
    </div>
  );
}

export function AddMenu({ shape, onAdd, onClose }) {
  const [query, setQuery] = useState("");
  const wanted = query.trim().toLowerCase();
  const found = offeredBlocks(shape).filter(({ name }) => name.toLowerCase().includes(wanted));
  return (
    <Menu label="Add a block" onClose={onClose}>
      <div className="relative pb-1">
        <MagnifyingGlassIcon
          size={16}
          aria-hidden="true"
          className="absolute top-2.5 left-3 text-muted max-md:top-3.5"
        />
        <input
          type="search"
          aria-label="Search blocks"
          placeholder="Search blocks"
          autoComplete="off"
          value={query}
          onChange={({ target }) => setQuery(target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            if (found.length) onAdd(found[0]);
          }}
          className="h-9 w-full rounded-md border border-transparent bg-subtle pr-3 pl-9 outline-none placeholder:text-muted focus:border-control focus-visible:outline-none max-md:h-11 max-md:text-lg"
        />
      </div>
      <p role="status" className={wanted ? "px-2 py-1 text-muted" : "sr-only"}>
        {wanted && (found.length ? `${found.length} found` : `No block has "${query.trim()}" in its name.`)}
      </p>
      {found.map((kind) => (
        <Item key={kind.id} icon={ICONS[kind.id]} name={kind.name} title={kind.about} onClick={() => onAdd(kind)} />
      ))}
    </Menu>
  );
}

export function BlockMenu({ tool, shape, place, count, engine, onClose }) {
  const allowed = allowedBlocks(shape);
  const now = tool.block();
  const turns = TURN.filter(
    ([, , { type, level, style }]) =>
      type === "paragraph" ||
      (allowed.includes(style === "checklist" ? "checklist" : type) && !(level < largestHeading(shape))),
  );
  const run = (action) => () => {
    onClose(false);
    action();
  };
  return (
    <Menu label={`Block ${place + 1}, ${blockName(now)}`} onClose={onClose}>
      {!["image", "delimiter"].includes(tool.type) && (
        <div role="group" aria-label="Turn into" className="mb-1.5 border-b pb-1.5">
          <p className="px-2 py-1 text-muted">Turn into</p>
          <div className="grid grid-cols-2">
            {turns.map(([name, icon, to]) => (
              <Item key={name} icon={icon} name={name} onClick={run(() => engine.turn(tool, to))} />
            ))}
          </div>
        </div>
      )}
      {place > 0 && <Item icon={ArrowUpIcon} name="Move up" onClick={run(() => engine.move(tool, -1))} />}
      {place < count - 1 && <Item icon={ArrowDownIcon} name="Move down" onClick={run(() => engine.move(tool, 1))} />}
      <Item icon={CopyIcon} name="Duplicate" onClick={run(() => engine.duplicate(tool))} />
      <Item icon={TrashIcon} name="Remove" danger onClick={run(() => engine.remove(tool))} />
    </Menu>
  );
}

/** The two buttons at the left of a block. */
export function SideTools({ tool, place, menu, engine, onMenu }) {
  return (
    <>
      <Button
        variant="ghost"
        size="icon"
        aria-label={`Add a block after block ${place + 1}`}
        aria-expanded={menu === "add"}
        className={cn("size-8", TOOL)}
        onClick={() => engine.openAdd(tool)}
      >
        <PlusIcon size={16} aria-hidden="true" />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        aria-label={`Move or change block ${place + 1}`}
        aria-expanded={menu === "block"}
        aria-keyshortcuts="Control+."
        title="Move or change (Ctrl + .)"
        className={cn("size-8", TOOL)}
        onClick={() => onMenu(tool, menu === "block" ? null : "block")}
      >
        <DotsSixVerticalIcon size={16} aria-hidden="true" />
      </Button>
    </>
  );
}

/** The same below the chosen block, where there is no room at its left. */
export function RowTools({ tool, place, count, menu, engine, onMenu }) {
  const tools = [
    [PlusIcon, `Add a block after block ${place + 1}`, () => engine.openAdd(tool), menu === "add"],
    place > 0 && [ArrowUpIcon, `Move block ${place + 1} up`, () => engine.move(tool, -1)],
    place < count - 1 && [ArrowDownIcon, `Move block ${place + 1} down`, () => engine.move(tool, 1)],
    [
      DotsThreeIcon,
      `Change block ${place + 1}`,
      () => onMenu(tool, menu === "block" ? null : "block"),
      menu === "block",
    ],
  ].filter(Boolean);
  return (
    <div
      role="group"
      aria-label={`Tools of block ${place + 1}`}
      className="mt-1.5 mb-0.5 flex gap-0.5 border-t pt-1 @min-[520px]/writing:hidden"
    >
      {tools.map(([Icon, label, act, open]) => (
        <Button
          key={label}
          variant="ghost"
          size="icon"
          aria-label={label}
          aria-expanded={open}
          className={cn("size-11", TOOL)}
          onClick={act}
        >
          <Icon size={16} aria-hidden="true" />
        </Button>
      ))}
    </div>
  );
}

const MARKS = [
  ["bold", "Bold", TextBIcon, "Ctrl + B"],
  ["italic", "Italic", TextItalicIcon, "Ctrl + I"],
  ["strike", "Strikethrough", TextStrikethroughIcon, "Ctrl + Shift + X"],
  ["code", "Code", CodeIcon, "Ctrl + E"],
];

/** Stands above the block whose words are chosen. */
export function FormatBar({ marked, linking, engine, onLink }) {
  return (
    <div
      role="toolbar"
      aria-label="Format the chosen text"
      // The words stay chosen while a button is pressed.
      onMouseDown={(event) => event.preventDefault()}
      className="mb-1.5 inline-flex max-w-full flex-wrap gap-0.5 rounded-md border bg-background p-0.5"
    >
      {MARKS.map(([mark, name, Icon, keys]) => (
        <Button
          key={mark}
          variant="ghost"
          size="icon"
          aria-label={name}
          title={`${name} (${keys})`}
          aria-pressed={marked[mark]}
          className="aria-pressed:bg-selected aria-pressed:text-foreground"
          onClick={() => engine.mark(marked.input, marked.place, mark, !marked[mark])}
        >
          <Icon size={16} aria-hidden="true" />
        </Button>
      ))}
      <Button
        variant="ghost"
        size="icon"
        aria-label="Link"
        title="Link (Ctrl + K)"
        aria-pressed={marked.link}
        aria-expanded={linking}
        className="aria-pressed:bg-selected aria-pressed:text-foreground"
        onClick={onLink}
      >
        <LinkSimpleIcon size={16} aria-hidden="true" />
      </Button>
    </div>
  );
}

export function LinkForm({ id, target, engine, onClose }) {
  const [address, setAddress] = useState(target.link);
  const [wrong, setWrong] = useState(false);
  const typed = address.trim();
  function apply() {
    if (typed && !isLink(typed)) return setWrong(true);
    onClose();
    engine.setLink(target, typed);
  }
  function press(event) {
    if (!["Enter", "Escape"].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") return apply();
    onClose();
    engine.back(target);
  }
  return (
    <div className="mb-2.5 flex flex-wrap items-end gap-3 rounded-md border bg-background p-3 text-sm">
      <div className="min-w-0 flex-1 basis-56" onKeyDown={press}>
        <Field
          label="Link to"
          name={`${id}-link`}
          autoFocus
          value={address}
          problem={wrong && WRONG_LINK}
          placeholder="https://"
          inputMode="url"
          spellCheck={false}
          autoCapitalize="none"
          onChange={({ target }) => {
            setAddress(target.value);
            setWrong(false);
          }}
        />
      </div>
      <Button onClick={apply}>{typed || !target.link ? "Set link" : "Remove link"}</Button>
      <Button
        variant="ghost"
        onClick={() => {
          onClose();
          engine.back(target);
        }}
      >
        Cancel
      </Button>
    </div>
  );
}

const Buttons = ({ children }) => <div className="flex flex-wrap items-center gap-2 pt-2.5 text-sm">{children}</div>;
const DARKER = "bg-selected hover:bg-line";

/** The picture itself, or the choice from Media while there is none. */
export function PicturePart({ id, tool, base, mayUpload, choosing, engine, onChoosing }) {
  const media = useMedia(base, tool.media);
  const [chosen, setChosen] = useState(null);
  const shown = chosen?.id === tool.media ? chosen : media;
  if (choosing || !tool.media) {
    return (
      <div className="rounded-md border bg-background px-3 text-sm [&>div]:border-y-0">
        <Picker
          base={base}
          id={`${id}-${tool.key}`}
          label="the picture"
          shape={{ kinds: ["image"] }}
          mayUpload={mayUpload}
          without={[]}
          onChoose={(file) => {
            setChosen(file);
            onChoosing(null);
            engine.setPicture(tool, file.id);
          }}
          onClose={() => {
            onChoosing(null);
            if (tool.media) tool.focus();
            else engine.remove(tool);
          }}
        />
      </div>
    );
  }
  return <PictureFrame media={shown} />;
}

function PictureButtons({ tool, base, onChoosing }) {
  return (
    <Buttons>
      <Button size="compact" className={DARKER} onClick={() => onChoosing(tool)}>
        Choose another
      </Button>
      <Button asChild size="compact" className={DARKER}>
        <a href={`${base}/media/${tool.media}`} target="_blank" rel="noreferrer">
          Open in Media
        </a>
      </Button>
    </Buttons>
  );
}

const TABLE = [
  [
    "Add row",
    ([rows]) => rows < 100,
    (cells, [row]) => [
      cells.toSpliced(
        row + 1,
        0,
        cells[0].map(() => []),
      ),
      [row + 1, 0],
    ],
  ],
  [
    "Add column",
    ([, columns]) => columns < 12,
    (cells, [row, column]) => [cells.map((line) => line.toSpliced(column + 1, 0, [])), [row, column + 1]],
  ],
  [
    "Remove row",
    ([rows]) => rows > 1,
    (cells, [row, column]) => [cells.toSpliced(row, 1), [Math.max(0, row - 1), column]],
  ],
  [
    "Remove column",
    ([, columns]) => columns > 1,
    (cells, [row, column]) => [cells.map((line) => line.toSpliced(column, 1)), [row, Math.max(0, column - 1)]],
  ],
];

function TableButtons({ tool, engine }) {
  const { content, withHeadings } = tool.read();
  const size = [content.length, content[0].length];
  return (
    <Buttons>
      {TABLE.filter(([, fits]) => fits(size)).map(([name, , change]) => (
        <Button key={name} size="compact" className={DARKER} onClick={() => engine.setTable(tool, change)}>
          {name}
        </Button>
      ))}
      <CheckRow
        label="The first row is a heading"
        checked={withHeadings}
        onChange={({ target }) => engine.setTable(tool, (cells) => [cells], target.checked)}
      />
    </Buttons>
  );
}

/** What went wrong with one block, and what its kind needs below it. */
export function BelowBlock({ tool, shape, base, problem, chosen, choosing, engine, onChoosing }) {
  const refused = refusedBlock(tool.block(), shape);
  const picture = tool.type === "image" && tool.media && !choosing;
  return (
    <>
      {problem && (
        <p className="flex items-start gap-1.5 pt-2 text-sm">
          <XCircleIcon size={16} aria-hidden="true" className="mt-0.5 shrink-0 text-danger" />
          {problemText(problem)}
        </p>
      )}
      {refused && (
        <p className="flex items-start gap-1.5 pt-2 text-sm">
          <WarningIcon size={16} aria-hidden="true" className="mt-0.5 shrink-0 text-warning" />
          {refused}
        </p>
      )}
      {(refused || problem) && (
        <Buttons>
          {refused && !["image", "delimiter"].includes(tool.type) && (
            <Button size="compact" className={DARKER} onClick={() => engine.turn(tool, { type: "paragraph" })}>
              Turn into text
            </Button>
          )}
          {problem && picture && (
            <Button size="compact" className={DARKER} onClick={() => onChoosing(tool)}>
              Choose another
            </Button>
          )}
          <Button size="compact" className={DARKER} onClick={() => engine.remove(tool)}>
            Remove block
          </Button>
        </Buttons>
      )}
      {chosen && picture && !problem && <PictureButtons tool={tool} base={base} onChoosing={onChoosing} />}
      {chosen && tool.type === "table" && <TableButtons tool={tool} engine={engine} />}
    </>
  );
}
