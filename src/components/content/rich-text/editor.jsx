"use client";

import { useCallback, useEffect, useEffectEvent, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ArrowClockwiseIcon, ArrowCounterClockwiseIcon } from "@phosphor-icons/react";

import {
  AddMenu,
  BelowBlock,
  BlockMenu,
  FormatBar,
  LinkForm,
  PicturePart,
  RowTools,
  SideTools,
} from "@/components/content/rich-text/block-tools";
import { startEngine } from "@/components/content/rich-text/engine";
import { Button } from "@/components/ui/button";
import { blocksOf } from "@/lib/rich-text";

function pasteWords({ count, looks, pictures }) {
  const left = [
    looks && "Colors, fonts",
    pictures > 0 && `${pictures} ${pictures === 1 ? "picture" : "pictures"}`,
  ].filter(Boolean);
  return [
    `Pasted as ${count} ${count === 1 ? "block" : "blocks"}.`,
    left.length > 0 &&
      `${left.join(" and ")} ${left.length === 1 && !looks && pictures === 1 ? "was" : "were"} left out.`,
    pictures > 0 && "Add pictures from Media.",
  ]
    .filter(Boolean)
    .join(" ");
}

/** `onChange` gets `{ blocks }`, or `undefined` when nothing is written. `onReady` is called once the text can be changed. */
export default function Editor({ id, label, shape, base, mayUpload, value, problems, onChange, onReady, onFailed }) {
  const holder = useRef(null);
  const [engine, setEngine] = useState(null);
  const [{ tools, undo, redo }, setView] = useState({ tools: [], undo: false, redo: false });
  const [chosen, setChosen] = useState(null);
  const [marked, setMarked] = useState(null);
  const [linking, setLinking] = useState(null);
  const [menu, setMenu] = useState(null);
  const [choosing, setChoosing] = useState(null);
  const [pasted, setPasted] = useState(null);
  const [said, setSaid] = useState("");
  // What this editor gave out last. Any other value came from outside.
  const given = useRef(value);
  const made = useRef(null);

  const changed = useEffectEvent((next) => {
    given.current = next;
    setPasted(null);
    onChange(next);
  });
  const marks = useEffectEvent((next) => !linking && setMarked(next));
  const start = useEffectEvent(() =>
    startEngine({
      holder: holder.current,
      id,
      label,
      shape,
      blocks: blocksOf(value),
      on: {
        change: (next) => changed(next),
        view: (view) =>
          setView((before) =>
            !view.fresh &&
            before.tools.length === view.tools.length &&
            before.tools.every((tool, index) => tool === view.tools[index]) &&
            before.undo === view.undo &&
            before.redo === view.redo
              ? before
              : view,
          ),
        chosen: setChosen,
        marked: (next) => marks(next),
        menu: (tool, name) => setMenu({ tool, name }),
        link: () => setLinking(made.current?.linkAt() ?? null),
        pasted: setPasted,
        say: setSaid,
      },
    }),
  );
  const ready = useEffectEvent(() => onReady());
  const failed = useEffectEvent(() => onFailed());

  useEffect(() => {
    let current = true;
    const started = start();
    made.current = started;
    started.ready.then(
      () => {
        if (!current) return;
        setEngine(started);
        ready();
      },
      () => current && failed(),
    );
    return () => {
      current = false;
      made.current = null;
      started.stop();
    };
  }, []);

  useEffect(() => {
    if (!engine || value === given.current) return;
    const other = JSON.stringify(value) !== JSON.stringify(given.current);
    given.current = value;
    if (other) engine.replace(blocksOf(value));
  }, [engine, value]);

  const openMenu = useCallback((tool, name) => {
    setMenu(name && { tool, name });
    if (!name) tool.focus();
  }, []);
  const closeMenu = useCallback(
    (back) => {
      setMenu(null);
      if (back) menu?.tool.focus(true);
    },
    [menu],
  );

  const wrong = new Map(problems.map((problem) => [problem.path.slice(id.length + 1).split("/")[0], problem]));
  const count = tools.length;
  return (
    <>
      <div ref={holder} className="rt-area" />
      {engine &&
        tools.map((tool, place) => {
          const open = menu?.tool === tool ? menu.name : null;
          const on = chosen === tool;
          const picking = choosing === tool;
          const common = { tool, place, count, engine, menu: open, onMenu: openMenu };
          return (
            <BlockParts key={tool.key} tool={tool}>
              <SideTools {...common} />
              {(marked?.tool === tool || linking?.tool === tool) && (
                <>
                  {marked && (
                    <FormatBar
                      marked={marked}
                      linking={Boolean(linking)}
                      engine={engine}
                      onLink={() => setLinking(linking ? null : engine.linkAt(marked))}
                    />
                  )}
                  {linking && (
                    <LinkForm
                      id={`${id}-${tool.key}`}
                      target={linking}
                      engine={engine}
                      onClose={() => setLinking(null)}
                    />
                  )}
                </>
              )}
              {tool.type === "image" && (
                <PicturePart
                  id={id}
                  tool={tool}
                  base={base}
                  mayUpload={mayUpload}
                  choosing={picking}
                  engine={engine}
                  onChoosing={setChoosing}
                />
              )}
              <>
                <BelowBlock
                  tool={tool}
                  shape={shape}
                  base={base}
                  problem={wrong.get(tool.id)}
                  chosen={on}
                  choosing={picking}
                  engine={engine}
                  onChoosing={setChoosing}
                />
                {pasted?.tool === tool && (
                  <div role="status" className="pt-2 text-sm">
                    <p className="text-muted">{pasteWords(pasted)}</p>
                    <Button
                      size="compact"
                      className="mt-2 bg-selected hover:bg-line"
                      onClick={() => {
                        setPasted(null);
                        engine.undo();
                      }}
                    >
                      Undo the paste
                    </Button>
                  </div>
                )}
                {on && <RowTools {...common} />}
                {open === "add" && (
                  <AddMenu
                    shape={shape}
                    onClose={closeMenu}
                    onAdd={(kind) => {
                      setMenu(null);
                      engine.add(tool, kind);
                    }}
                  />
                )}
                {open === "block" && <BlockMenu {...common} shape={shape} onClose={closeMenu} />}
              </>
            </BlockParts>
          );
        })}
      {engine && (
        <div className="flex items-center justify-between gap-2 px-3 py-2 text-sm text-muted">
          <Button
            variant="ghost"
            size="compact"
            className="text-foreground hover:bg-selected"
            onClick={() => engine.openAdd()}
          >
            Add a block
          </Button>
          <span className="flex items-center gap-0.5">
            <span className="pr-2">{count === 1 ? "1 block" : `${count} blocks`}</span>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Undo"
              title="Undo (Ctrl + Z)"
              disabled={!undo}
              className="hover:bg-selected disabled:opacity-35"
              onClick={engine.undo}
            >
              <ArrowCounterClockwiseIcon size={16} aria-hidden="true" />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Redo"
              title="Redo (Ctrl + Shift + Z)"
              disabled={!redo}
              className="hover:bg-selected disabled:opacity-35"
              onClick={engine.redo}
            >
              <ArrowClockwiseIcon size={16} aria-hidden="true" />
            </Button>
          </span>
        </div>
      )}
      <p role="status" className="sr-only">
        {said}
      </p>
    </>
  );
}

/** Puts the parts of the page into the places that a block keeps for them. */
function BlockParts({ tool, children: [tools, before, picture, after] }) {
  return (
    <>
      {createPortal(tools, tool.tools)}
      {createPortal(before, tool.before)}
      {picture && createPortal(picture, tool.picture)}
      {createPortal(after, tool.after)}
    </>
  );
}
