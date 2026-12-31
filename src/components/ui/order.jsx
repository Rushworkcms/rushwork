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

const sayNumber = (name, place, count) => `${name} is now number ${place} of ${count}.`;

/**
 * What a list needs so that a person can order it. `names` are those of its rows, and `onMove(from, to)` gets places
 * from 0. `list`, `row(place)` and `handle(place)` are attributes, and `line(place)` shows where a dragged row lands.
 */
export function useOrder({ names, onMove, say = sayNumber }) {
  const [drag, setDrag] = useState(null);
  const [said, setSaid] = useState("");
  const count = names.length;

  function move(from, to) {
    if (to < 0 || to >= count || from === to) return;
    onMove(from, to);
    setSaid(say(names[from], to + 1, count));
  }

  return {
    move,
    said,
    dragged: drag?.from,
    list: {
      onDrop(event) {
        if (!drag) return;
        event.preventDefault();
        move(drag.from, drag.gap > drag.from ? drag.gap - 1 : drag.gap);
        setDrag(null);
      },
    },
    row: (place) => ({
      onDragOver(event) {
        if (!drag) return;
        event.preventDefault();
        const { top, height } = event.currentTarget.getBoundingClientRect();
        const gap = event.clientY < top + height / 2 ? place : place + 1;
        if (gap !== drag.gap) setDrag({ ...drag, gap });
      },
    }),
    handle: (place) => ({
      draggable: true,
      "aria-hidden": true,
      onDragStart(event) {
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", names[place]);
        event.dataTransfer.setDragImage(event.currentTarget.closest("li"), 12, 20);
        setDrag({ from: place, gap: place });
      },
      onDragEnd: () => setDrag(null),
    }),
    line: (place) =>
      drag &&
      (drag.gap === place || (drag.gap === count && place === count - 1)) && (
        <span
          aria-hidden="true"
          className={cn(
            "pointer-events-none absolute inset-x-0 h-0.5 bg-brand",
            drag.gap === place ? "-top-px" : "-bottom-px",
          )}
        />
      ),
  };
}

/** Move up and Move down for the row at `place`. */
export function MoveButtons({ name, place, count, onMove }) {
  return [
    ["up", ArrowUpIcon, -1, place === 0],
    ["down", ArrowDownIcon, 1, place === count - 1],
  ].map(([word, Icon, step, atEnd]) => (
    <Button
      key={word}
      variant="ghost"
      size="icon"
      aria-label={`Move ${name} ${word}`}
      aria-disabled={atEnd}
      className="aria-disabled:opacity-40"
      onClick={() => onMove(place, place + step)}
    >
      <Icon size={16} aria-hidden="true" />
    </Button>
  ));
}

/**
 * Rows that a person can put into another order: with the handle, or with Move up and Move down.
 * `rows` are `{ id, name, content, actions, below }`. `onMove(from, to)` gets places from 0.
 */
export function OrderedRows({ label, rows, disabled, onMove }) {
  const order = useOrder({ names: rows.map(({ name }) => name), onMove });
  return (
    <>
      <ol aria-label={label} className="border-t" {...order.list}>
        {rows.map(({ id, name, content, actions, below }, place) => (
          <li
            key={id}
            {...order.row(place)}
            className={cn("relative border-b", order.dragged === place && "bg-subtle")}
          >
            {order.line(place)}
            <div className="flex min-h-13 flex-wrap items-center gap-x-2 gap-y-1 py-1.5">
              {!disabled && (
                <span
                  {...order.handle(place)}
                  className="grid h-9 w-6 shrink-0 cursor-grab place-items-center text-muted hover:text-foreground pointer-coarse:hidden"
                >
                  <DotsSixVerticalIcon size={16} />
                </span>
              )}
              <div className="min-w-0 flex-1 basis-40">{content}</div>
              <div className="flex items-center gap-1">
                {!disabled && <MoveButtons name={name} place={place} count={rows.length} onMove={order.move} />}
                {actions}
              </div>
            </div>
            {below}
          </li>
        ))}
      </ol>
      <p role="status" className="sr-only">
        {order.said}
      </p>
    </>
  );
}
