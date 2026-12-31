"use client";

import { useState } from "react";

import { KindIcon } from "@/components/content/builder/kinds";
import { Button } from "@/components/ui/button";
import { SearchField } from "@/components/ui/toolbar";
import { cn } from "@/lib/cn";

/**
 * The kinds of fields, to add one. `beside` is the column next to the list, which shares the height of the window
 * between its rows. Otherwise it opens in the page. `refused(kind)` says why a kind cannot be added, or nothing.
 */
export function Library({ kinds, beside, refused, onAdd, onClose }) {
  const [query, setQuery] = useState("");
  const wanted = query.trim().toLowerCase();
  const found = kinds.filter(({ name, explanation }) => `${name} ${explanation}`.toLowerCase().includes(wanted));
  const groups = [...new Set(found.map(({ group }) => group))];
  const label = beside ? "Add a field" : "Kinds of fields";

  return (
    <section
      aria-label={label}
      onKeyDown={(event) => event.key === "Escape" && onClose?.()}
      className={
        beside
          ? "sticky top-0 px-3 pt-5 pb-4 [--kind:clamp(28px,calc((100dvh-268px)/17),36px)]"
          : "border-b px-edge pt-5 pb-7"
      }
    >
      <div className={cn("flex min-h-9 items-center justify-between gap-3 pb-3", beside && "min-h-0 px-2")}>
        <h2 className="text-lg leading-[1.4] font-medium">Add a field</h2>
        {onClose && (
          <Button size="compact" onClick={onClose}>
            Close
          </Button>
        )}
      </div>
      <SearchField
        label="Search kinds"
        className="sm:max-w-none"
        value={query}
        autoFocus={!beside}
        onChange={({ target }) => setQuery(target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter") return;
          event.preventDefault();
          const first = wanted && found.find(({ kind }) => !refused(kind));
          if (first) onAdd(first);
        }}
      />
      <div className={cn(!beside && "grid gap-x-6 @min-[520px]/builder:grid-cols-2 @min-[760px]/builder:grid-cols-4")}>
        {groups.map((group) => (
          <div key={group} role="group" aria-label={group}>
            <h3 className="px-2 pt-4 pb-1 text-xs text-muted">{group}</h3>
            <ul>
              {found
                .filter((kind) => kind.group === group)
                .map((kind) => {
                  const why = refused(kind.kind);
                  return (
                    <li key={kind.kind}>
                      <button
                        type="button"
                        title={why || kind.explanation}
                        aria-disabled={Boolean(why)}
                        onClick={() => !why && onAdd(kind)}
                        className={cn(
                          "flex w-full items-center gap-2.5 rounded-md px-2 text-left hover:bg-subtle aria-disabled:cursor-default aria-disabled:text-muted",
                          beside ? "h-(--kind)" : "min-h-9 py-1 max-md:min-h-11 pointer-coarse:min-h-11",
                        )}
                      >
                        <KindIcon kind={kind.kind} />
                        <span className="min-w-0">
                          {kind.name}
                          {why && <span className="text-sm">, {why}</span>}
                        </span>
                      </button>
                    </li>
                  );
                })}
            </ul>
          </div>
        ))}
      </div>
      <p role="status" className={found.length ? "sr-only" : "px-2 pt-4 text-muted"}>
        {found.length ? (wanted ? `${found.length} found` : "") : `No kind of field has "${query.trim()}" in its name.`}
      </p>
    </section>
  );
}
