"use client";

import { useEffect, useId, useRef, useState } from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { CaretRightIcon } from "@phosphor-icons/react";

import { cn } from "@/lib/cn";

const ROW =
  "relative flex min-h-8 w-full items-center gap-2 rounded-md px-3 py-1 text-left hover:text-foreground max-lg:min-h-11 pointer-coarse:min-h-11";
// Lies on the line of its branch and shows where the reader is.
const HERE =
  "aria-[current=page]:font-medium aria-[current=page]:text-foreground before:absolute before:inset-y-1 before:-left-[1.5px] before:w-0.5 aria-[current=page]:before:bg-foreground";

/** The keys of every branch that has to be open to see this page. */
function pathTo(url, items) {
  for (const { key, url: own, children } of items) {
    if (own === url) return [];
    const rest = children && pathTo(url, children);
    if (rest) return [key, ...rest];
  }
  return null;
}

const opened = (keys) => Object.fromEntries((keys ?? []).map((key) => [key, true]));

function Items({ items, depth, branch, here, choices, onChoose, onToggle }) {
  return (
    <ul id={branch} className={cn(depth > 0 && "mb-1 ml-[18px] border-l")}>
      {items.map(({ key, name, url, children }, index) => (
        <li key={key}>
          {children ? (
            <Branch
              {...{ name, items: children, depth, here, choices, onChoose, onToggle }}
              id={key}
              // The first section, and the few groups right inside of a section. The API has too many to show at once.
              open={choices[key] ?? (depth === 0 ? index < 2 : depth === 1 && children.every((child) => child.url))}
            />
          ) : (
            <Link
              href={url}
              onClick={onChoose}
              aria-current={here === url ? "page" : undefined}
              className={cn(ROW, "text-muted", depth > 0 ? HERE : "font-medium aria-[current=page]:text-foreground")}
            >
              {name}
            </Link>
          )}
        </li>
      ))}
    </ul>
  );
}

function Branch({ id, name, items, depth, open, onToggle, ...rest }) {
  const list = useId();
  return (
    <>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={list}
        onClick={() => onToggle(id, !open)}
        className={cn(ROW, "justify-between font-medium", depth > 0 && "text-sm")}
      >
        {name}
        <CaretRightIcon
          size={14}
          aria-hidden="true"
          className={cn("shrink-0 text-muted transition-transform duration-[120ms]", open && "rotate-90")}
        />
      </button>
      <div hidden={!open}>
        <Items {...rest} items={items} depth={depth + 1} branch={list} onToggle={onToggle} />
      </div>
    </>
  );
}

/** Sections, groups and pages. Every level hangs on a line of its own, and the page that is open is marked on it. */
export function DocsTree({ items, shown = true, onChoose }) {
  const here = usePathname();
  const nav = useRef(null);
  const [state, setState] = useState(() => ({ here, choices: opened(pathTo(here, items)) }));
  // Another page opens the branches that lead to it and closes none.
  if (state.here !== here) setState({ here, choices: { ...state.choices, ...opened(pathTo(here, items)) } });

  // `shown` is false while the menu of a phone is closed, and nothing can be scrolled to in there.
  useEffect(() => {
    const link = shown && nav.current.querySelector('[aria-current="page"]');
    if (!link) return;
    // `scrollIntoView` would move the page as well.
    const box = nav.current.parentElement;
    const [row, frame] = [link.getBoundingClientRect(), box.getBoundingClientRect()];
    if (row.top < frame.top || row.bottom > frame.bottom) box.scrollTop += row.top - frame.top - frame.height / 2;
  }, [here, shown]);

  return (
    <nav ref={nav} aria-label="Documentation" className="pb-4">
      <Items
        items={items}
        depth={0}
        here={here}
        choices={state.choices}
        onChoose={onChoose}
        onToggle={(key, open) => setState((now) => ({ ...now, choices: { ...now.choices, [key]: open } }))}
      />
    </nav>
  );
}
