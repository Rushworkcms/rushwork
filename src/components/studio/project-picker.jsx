"use client";

import Link from "next/link";
import { ArchiveIcon, CaretUpDownIcon, CheckIcon, LockIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";

const ITEM =
  "flex min-h-10 items-center justify-between gap-3 rounded-md px-2 outline-none data-highlighted:bg-selected max-md:min-h-11 pointer-coarse:min-h-11";
const STATE = { archived: [ArchiveIcon, "Archived"], suspended: [LockIcon, "Suspended"] };

export function ProjectPicker({ project, projects }) {
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger className="flex h-9 min-w-0 items-center gap-2 rounded-md px-2 font-medium hover:bg-subtle data-[state=open]:bg-subtle max-md:h-11 pointer-coarse:h-11">
        <span
          aria-hidden="true"
          className="grid size-6 shrink-0 place-items-center rounded-md bg-selected text-sm font-medium"
        >
          {[...project.name][0]}
        </span>
        <span className="sr-only">Project:</span>
        <span className="truncate">{project.name}</span>
        <CaretUpDownIcon size={14} className="shrink-0 text-muted" aria-hidden="true" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Content
        align="start"
        sideOffset={4}
        className="z-10 max-h-[60dvh] w-64 overflow-y-auto rounded-md border bg-subtle p-1 outline-none"
      >
        {projects.map(({ slug, name, state }) => {
          const [Icon, word] = STATE[state] ?? [];
          const here = slug === project.slug;
          return (
            <DropdownMenu.Item key={slug} asChild>
              <Link href={`/projects/${slug}`} aria-current={here || undefined} className={ITEM}>
                <span className="truncate">{name}</span>
                {here && <CheckIcon size={16} className="shrink-0" aria-hidden="true" />}
                {!here && Icon && (
                  <span className="inline-flex shrink-0 items-center gap-1.5 text-sm text-muted">
                    <Icon size={16} aria-hidden="true" />
                    {word}
                  </span>
                )}
              </Link>
            </DropdownMenu.Item>
          );
        })}
        <DropdownMenu.Separator className="-mx-1 my-1 h-px bg-line" />
        <DropdownMenu.Item asChild>
          <Link href="/projects" className={ITEM}>
            All projects
          </Link>
        </DropdownMenu.Item>
      </DropdownMenu.Content>
    </DropdownMenu.Root>
  );
}
