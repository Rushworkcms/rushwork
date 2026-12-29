"use client";

import { useState } from "react";
import { ArrowDownIcon, ArrowUpIcon, DotsSixVerticalIcon } from "@phosphor-icons/react";

import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";

/** The list with one item moved to another place. */
export function moved(list, from, to) {
  const next = [...list];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/**
 * Rows that a person can put into another order: with the handle, or with Move up and Move down.
 * `rows` are `{ id, name, content, actions, below }`. `onMove(from, to)` gets places from 0.
 */
export function OrderedRows({ label, rows, disabled, onMove }) {
  const [drag, setDrag] = useState(null);
  const [said, setSaid] = useState("");

  function move(from, to) {
    if (to < 0 || to >= rows.length || from === to) return;
    onMove(from, to);
    setSaid(`${rows[from].name} is now number ${to + 1} of ${rows.length}.`);
  }

  function over(event, place) {
    if (!drag) return;
    event.preventDefault();
    const { top, height } = event.currentTarget.getBoundingClientRect();
    const gap = event.clientY < top + height / 2 ? place : place + 1;
    if (gap !== drag.gap) setDrag({ ...drag, gap });
  }

  function drop(event) {
    if (!drag) return;
    event.preventDefault();
    move(drag.from, drag.gap > drag.from ? drag.gap - 1 : drag.gap);
    setDrag(null);
  }

  return (
    <>
      <ol aria-label={label} className="border-t" onDrop={drop}>
        {rows.map(({ id, name, content, actions, below }, place) => (
          <li
            key={id}
            onDragOver={(event) => over(event, place)}
            className={cn("relative border-b", drag?.from === place && "bg-subtle")}
          >
            {drag && (drag.gap === place || (drag.gap === rows.length && place === rows.length - 1)) && (
              <span
                aria-hidden="true"
                className={cn(
                  "pointer-events-none absolute inset-x-0 h-0.5 bg-brand",
                  drag.gap === place ? "-top-px" : "-bottom-px",
                )}
              />
            )}
            <div className="flex min-h-13 flex-wrap items-center gap-x-2 gap-y-1 py-1.5">
              {!disabled && (
                <span
                  draggable
                  aria-hidden="true"
                  onDragStart={(event) => {
                    event.dataTransfer.effectAllowed = "move";
                    event.dataTransfer.setData("text/plain", name);
                    event.dataTransfer.setDragImage(event.currentTarget.closest("li"), 12, 20);
                    setDrag({ from: place, gap: place });
                  }}
                  onDragEnd={() => setDrag(null)}
                  className="grid h-9 w-6 shrink-0 cursor-grab place-items-center text-muted hover:text-foreground pointer-coarse:hidden"
                >
                  <DotsSixVerticalIcon size={16} />
                </span>
              )}
              <div className="min-w-0 flex-1 basis-40">{content}</div>
              <div className="flex items-center gap-1">
                {!disabled && (
                  <>
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label={`Move ${name} up`}
                      aria-disabled={place === 0}
                      className="aria-disabled:opacity-40"
                      onClick={() => move(place, place - 1)}
                    >
                      <ArrowUpIcon size={16} aria-hidden="true" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label={`Move ${name} down`}
                      aria-disabled={place === rows.length - 1}
                      className="aria-disabled:opacity-40"
                      onClick={() => move(place, place + 1)}
                    >
                      <ArrowDownIcon size={16} aria-hidden="true" />
                    </Button>
                  </>
                )}
                {actions}
              </div>
            </div>
            {below}
          </li>
        ))}
      </ol>
      <p role="status" className="sr-only">
        {said}
      </p>
    </>
  );
}
