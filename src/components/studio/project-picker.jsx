"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { ArchiveIcon, CaretUpDownIcon, CheckIcon, LockIcon } from "@phosphor-icons/react";
import { Popover } from "radix-ui";

import { SearchField } from "@/components/ui/toolbar";
import { get } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

const ITEM =
  "flex min-h-10 items-center justify-between gap-3 rounded-md px-2 outline-none hover:bg-selected focus-visible:bg-selected max-md:min-h-11 pointer-coarse:min-h-11";
const STATE = { archived: [ArchiveIcon, "Archived"], suspended: [LockIcon, "Suspended"] };

/** `projects` are the first ones by name. Only when there are `more`, the server searches. */
function useSearch(projects, more) {
  const [query, setQuery] = useState("");
  const [answer, setAnswer] = useState({});
  const words = query.trim().toLowerCase();
  const asks = more && words !== "";

  useEffect(() => {
    if (!asks) return;
    let current = true;
    const wait = setTimeout(async () => {
      const { data, error } = await get(`/projects/names?${new URLSearchParams({ search: words })}`);
      if (current) setAnswer({ words, ...(error ? { problem: generalProblem(error).text } : data) });
    }, 250);
    return () => {
      current = false;
      clearTimeout(wait);
    };
  }, [asks, words]);

  if (!asks) return { query, setQuery, found: projects.filter(({ name }) => name.toLowerCase().includes(words)), more };
  if (answer.words !== words) return { query, setQuery, found: [], waiting: true };
  return { query, setQuery, found: answer.projects ?? [], more: answer.more, problem: answer.problem };
}

function Menu({ project, projects, more: many, onChoose }) {
  const { query, setQuery, found, waiting, more, problem } = useSearch(projects, many);
  const panel = useRef(null);

  // Tab works as everywhere. The arrow keys are the quick way from the field into the list.
  function move(event) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const stops = [...panel.current.querySelectorAll("input, a")];
    stops[(stops.indexOf(document.activeElement) + step + stops.length) % stops.length].focus();
  }

  return (
    <div ref={panel} onKeyDown={move}>
      <SearchField
        label="Search your projects"
        value={query}
        onChange={({ target }) => setQuery(target.value)}
        className="mb-1 sm:max-w-none"
        inputClassName="bg-background"
      />
      <ul className="max-h-[50dvh] overflow-y-auto">
        {found.map(({ slug, name, state }) => {
          const [Icon, word] = STATE[state] ?? [];
          const here = slug === project.slug;
          return (
            <li key={slug}>
              <Link
                href={`/projects/${slug}`}
                aria-current={here || undefined}
                title={name}
                onClick={onChoose}
                className={ITEM}
              >
                <span className="truncate">{name}</span>
                {here && <CheckIcon size={16} className="shrink-0" aria-hidden="true" />}
                {!here && Icon && (
                  <span className="inline-flex shrink-0 items-center gap-1.5 text-sm text-muted">
                    <Icon size={16} aria-hidden="true" />
                    {word}
                  </span>
                )}
              </Link>
            </li>
          );
        })}
      </ul>
      <p role="status" className="px-2 text-sm text-muted not-empty:py-2">
        {waiting && "Searching..."}
        {problem}
        {!waiting && !problem && !found.length && `No project has "${query.trim()}" in its name.`}
        {more && found.length > 0 && "There are more. Type a part of the name."}
      </p>
      <div className="-mx-1 my-1 h-px bg-line" />
      <Link href="/projects" onClick={onChoose} className={ITEM}>
        All projects
      </Link>
    </div>
  );
}

export function ProjectPicker({ project, projects, more }) {
  const [open, setOpen] = useState(false);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger className="flex h-9 min-w-0 items-center gap-2 rounded-md px-2 font-medium hover:bg-subtle data-[state=open]:bg-subtle max-md:h-11 pointer-coarse:h-11">
        <span
          aria-hidden="true"
          className="grid size-6 shrink-0 place-items-center rounded-md bg-selected text-sm font-medium"
        >
          {[...project.name][0]}
        </span>
        <span className="sr-only">Project:</span>
        <span className="truncate">{project.name}</span>
        <CaretUpDownIcon size={14} className="shrink-0 text-muted" aria-hidden="true" />
      </Popover.Trigger>
      <Popover.Content
        align="start"
        sideOffset={4}
        collisionPadding={8}
        aria-label="Your projects"
        className="z-10 w-64 rounded-md border bg-subtle p-1 outline-none"
      >
        <Menu project={project} projects={projects} more={more} onChoose={() => setOpen(false)} />
      </Popover.Content>
    </Popover.Root>
  );
}
