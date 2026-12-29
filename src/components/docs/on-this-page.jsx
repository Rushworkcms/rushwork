"use client";

import { useEffect, useState } from "react";
import { CaretDownIcon } from "@phosphor-icons/react";

import { cn } from "@/lib/cn";

/** The heading that was passed last while scrolling. */
function useReading(headings) {
  const [reading, setReading] = useState(null);
  useEffect(() => {
    const find = () => {
      const passed = headings.filter(
        ({ url }) => document.getElementById(url.slice(1))?.getBoundingClientRect().top < 120,
      );
      setReading(passed.at(-1)?.url ?? headings[0]?.url);
    };
    find();
    addEventListener("scroll", find, { passive: true });
    return () => removeEventListener("scroll", find);
  }, [headings]);
  return reading;
}

// The same line as in the menu, with a mark at the part that is being read.
const LINK =
  "relative flex min-h-8 items-center rounded-md py-1 pr-2 text-sm hover:text-foreground before:absolute before:inset-y-1 before:-left-[1.5px] before:w-0.5 pointer-coarse:min-h-11";

function List({ headings, reading, onChoose }) {
  return (
    <ul className="border-l">
      {headings.map(({ title, url, depth }) => (
        <li key={url}>
          <a
            href={url}
            onClick={onChoose}
            aria-current={reading === url ? "true" : undefined}
            className={cn(
              LINK,
              "wrap-anywhere",
              depth > 2 ? "pl-7" : "pl-3.5",
              reading === url ? "font-medium before:bg-foreground" : "text-muted",
            )}
          >
            {title}
          </a>
        </li>
      ))}
    </ul>
  );
}

/** At the right of the text, and with `inline` as a line above it where there is no room at the right. */
export function OnThisPage({ headings, inline }) {
  const reading = useReading(headings);
  const [open, setOpen] = useState(false);
  if (headings.length < 2) return null;
  if (!inline) {
    return (
      <div className="border-l max-xl:hidden">
        <nav
          aria-label="On this page"
          className="sticky top-14 max-h-[calc(100dvh-56px)] overflow-y-auto px-6 pt-10 pb-6"
        >
          <p className="mb-1 text-sm font-medium">On this page</p>
          <List headings={headings} reading={reading} />
        </nav>
      </div>
    );
  }
  return (
    <div className="mt-6 border-y xl:hidden">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex min-h-11 w-full items-center justify-between gap-2 rounded-md font-medium"
      >
        On this page
        <CaretDownIcon size={16} className={cn("text-muted", open && "rotate-180")} aria-hidden="true" />
      </button>
      {open && (
        <nav aria-label="On this page" className="pb-3">
          <List headings={headings} reading={reading} onChoose={() => setOpen(false)} />
        </nav>
      )}
    </div>
  );
}
