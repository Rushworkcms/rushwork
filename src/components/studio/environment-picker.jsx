"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { ArchiveIcon, CaretUpDownIcon, CheckIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";

import { Environment } from "@/components/ui/status";
import { rememberEnvironment } from "@/lib/environments";

const ITEM =
  "flex min-h-10 items-center justify-between gap-3 rounded-md px-2 outline-none data-highlighted:bg-selected max-md:min-h-11 pointer-coarse:min-h-11";

/** Which environment the lists of this project show. `text` says what that means on the open page. */
export function EnvironmentPicker({ base, environments, chosen, text, mayOpen }) {
  const router = useRouter();
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger className="flex h-9 shrink-0 items-center gap-2 rounded-md px-2 font-medium hover:bg-subtle data-[state=open]:bg-subtle max-md:h-11 pointer-coarse:h-11">
        <span className="sr-only">Environment:</span>
        <Environment kind={chosen} />
        <CaretUpDownIcon size={14} className="shrink-0 text-muted" aria-hidden="true" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Content
        align="start"
        sideOffset={4}
        collisionPadding={8}
        className="z-10 w-64 rounded-md border bg-subtle p-1 outline-none"
      >
        <DropdownMenu.Label className="px-2 py-2 text-sm text-muted">{text}</DropdownMenu.Label>
        <DropdownMenu.RadioGroup
          value={chosen}
          onValueChange={(kind) => {
            rememberEnvironment(base, kind);
            router.refresh();
          }}
        >
          {environments.map(({ kind, archived_at }) => (
            <DropdownMenu.RadioItem key={kind} value={kind} className={ITEM}>
              <Environment kind={kind} />
              <span className="inline-flex shrink-0 items-center gap-1.5 text-sm text-muted">
                {archived_at && (
                  <>
                    <ArchiveIcon size={16} aria-hidden="true" />
                    Archived
                  </>
                )}
                <DropdownMenu.ItemIndicator>
                  <CheckIcon size={16} className="text-foreground" aria-hidden="true" />
                </DropdownMenu.ItemIndicator>
              </span>
            </DropdownMenu.RadioItem>
          ))}
        </DropdownMenu.RadioGroup>
        {mayOpen && (
          <>
            <DropdownMenu.Separator className="-mx-1 my-1 h-px bg-line" />
            <DropdownMenu.Item asChild>
              <Link href={`${base}/environments`} className={ITEM}>
                All environments
              </Link>
            </DropdownMenu.Item>
          </>
        )}
      </DropdownMenu.Content>
    </DropdownMenu.Root>
  );
}
