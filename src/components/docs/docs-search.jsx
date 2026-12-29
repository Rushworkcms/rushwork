"use client";

import { useEffect, useId, useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { MagnifyingGlassIcon } from "@phosphor-icons/react";

import { cn } from "@/lib/cn";

const WAIT = 150;

/** One line for each page or heading, without the marks that the search puts around words. */
function lines(results) {
  let page;
  return results
    .map(({ id, url, type, content }) => {
      const text = String(content).replace(/<\/?mark>/g, "");
      if (type === "page") page = text;
      return { id, url, text, page: type === "page" ? null : page };
    })
    .slice(0, 12);
}

/** The results open below the header and push nothing aside. Arrow keys choose, Enter opens. */
export function DocsSearch() {
  const router = useRouter();
  const list = useId();
  const box = useRef(null);
  const input = useRef(null);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState({ query: "", results: [] });
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const typed = query.trim();
  const ready = found.query === typed;

  useEffect(() => {
    if (!typed) return;
    const stop = new AbortController();
    const wait = setTimeout(async () => {
      try {
        const answer = await fetch(`/docs/search?query=${encodeURIComponent(typed)}`, { signal: stop.signal });
        if (!answer.ok) throw new Error("search");
        setFound({ query: typed, results: lines(await answer.json()) });
      } catch {
        if (!stop.signal.aborted) setFound({ query: typed, failed: true, results: [] });
      }
      setAt(0);
    }, WAIT);
    return () => {
      clearTimeout(wait);
      stop.abort();
    };
  }, [typed]);

  useEffect(() => {
    const focus = (event) => {
      const typing = event.target.closest?.("input, textarea, select, [contenteditable]");
      if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey || typing) return;
      event.preventDefault();
      input.current.focus();
    };
    const outside = (event) => !box.current?.contains(event.target) && setOpen(false);
    addEventListener("keydown", focus);
    addEventListener("pointerdown", outside);
    return () => {
      removeEventListener("keydown", focus);
      removeEventListener("pointerdown", outside);
    };
  }, []);

  function close() {
    setOpen(false);
    setQuery("");
  }

  function onKeyDown(event) {
    const { results } = found;
    if (event.key === "Escape") return close();
    if (event.key === "Enter" && ready && results[at]) {
      router.push(results[at].url);
      return close();
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || !results.length) return;
    event.preventDefault();
    setAt((at + step + results.length) % results.length);
  }

  const shown = open && typed;
  return (
    <div ref={box} className="relative ml-auto w-full max-w-[360px] min-w-0">
      <MagnifyingGlassIcon
        size={16}
        className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-muted"
        aria-hidden="true"
      />
      <input
        ref={input}
        type="search"
        role="combobox"
        aria-label="Search the documentation"
        aria-expanded={Boolean(shown)}
        aria-controls={list}
        aria-activedescendant={shown && ready && found.results.length ? `${list}-${at}` : undefined}
        placeholder="Search"
        autoComplete="off"
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onKeyDown={onKeyDown}
        className="h-9 w-full rounded-md border border-transparent bg-subtle pr-9 pl-9 outline-none placeholder:text-muted focus:border-control max-md:h-11 max-md:text-lg [&::-webkit-search-cancel-button]:hidden"
      />
      {!query && (
        <kbd
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 font-mono text-sm text-muted max-md:hidden"
        >
          /
        </kbd>
      )}
      <div
        className={cn(
          "absolute top-[calc(100%+8px)] right-0 max-h-[70dvh] w-full overflow-y-auto rounded-md border bg-subtle p-1 md:w-[440px]",
          !shown && "hidden",
        )}
      >
        <div id={list} role="listbox" aria-label="Results">
          {ready &&
            found.results.map(({ id, url, text, page }, index) => (
              <Link
                key={id}
                id={`${list}-${index}`}
                role="option"
                aria-selected={index === at}
                tabIndex={-1}
                href={url}
                onClick={close}
                onPointerMove={() => setAt(index)}
                className={cn("block rounded-md px-3 py-2", index === at && "bg-selected")}
              >
                <span className="line-clamp-2 wrap-anywhere">{text}</span>
                {page && <span className="block text-sm text-muted">{page}</span>}
              </Link>
            ))}
        </div>
        <p role="status" className={cn("px-3 py-2 text-muted", ready && found.results.length > 0 && "sr-only")}>
          {!ready
            ? "Searching..."
            : found.failed
              ? "The search did not answer. Try again."
              : found.results.length
                ? `${found.results.length} results`
                : `Nothing found for "${typed}". Try another word.`}
        </p>
      </div>
    </div>
  );
}
