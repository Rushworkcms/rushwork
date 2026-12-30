"use client";

import { useRef } from "react";
import Link from "next/link";
import { DotsThreeIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";

import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";

const ITEM =
  "flex min-h-10 w-full items-center rounded-md px-2 text-left outline-none data-highlighted:bg-selected max-md:min-h-11 pointer-coarse:min-h-11";

/**
 * Everything for one row that has no room beside it. `links` are `[name, href]`.
 * `questions` are `{ name, danger, ask }`. `ask(event)` opens a question below the row, which then takes the focus.
 */
export function RowMenu({ label, links, questions }) {
  const trigger = useRef(null);
  const asks = useRef(false);
  return (
    <span className="flex justify-end">
      <DropdownMenu.Root modal={false}>
        <DropdownMenu.Trigger asChild>
          <Button ref={trigger} variant="ghost" size="icon" aria-label={label}>
            <DotsThreeIcon size={20} aria-hidden="true" />
          </Button>
        </DropdownMenu.Trigger>
        {/* Outside of the table, because a table that measures its own width moves what floats in it. */}
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="end"
            sideOffset={4}
            collisionPadding={8}
            onCloseAutoFocus={(event) => {
              if (asks.current) event.preventDefault();
              asks.current = false;
            }}
            className="z-10 w-52 rounded-md border bg-subtle p-1 outline-none"
          >
            {links.map(([name, href]) => (
              <DropdownMenu.Item key={href} asChild>
                <Link href={href} className={ITEM}>
                  {name}
                </Link>
              </DropdownMenu.Item>
            ))}
            {links.length > 0 && questions.length > 0 && <DropdownMenu.Separator className="-mx-1 my-1 h-px bg-line" />}
            {questions.map(({ name, danger, ask }) => (
              <DropdownMenu.Item
                key={name}
                onSelect={() => {
                  asks.current = true;
                  ask({ currentTarget: trigger.current });
                }}
                className={cn(ITEM, danger && "text-danger")}
              >
                {name}
              </DropdownMenu.Item>
            ))}
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    </span>
  );
}
