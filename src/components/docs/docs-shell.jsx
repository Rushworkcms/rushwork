"use client";

import { useRef, useState } from "react";
import Link from "next/link";
import { ListIcon, XIcon } from "@phosphor-icons/react";

import { Logo } from "@/components/brand/logo";
import { DocsSearch } from "@/components/docs/docs-search";
import { DocsTree } from "@/components/docs/docs-tree";
import { ThemeSwitch } from "@/components/studio/theme-switch";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";

export function DocsShell({ items, children }) {
  const [menu, setMenu] = useState(false);
  const button = useRef(null);
  return (
    <div className="flex min-h-dvh flex-col">
      <a
        href="#content"
        className="sr-only rounded-md bg-foreground px-4 py-3 font-medium text-background focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-10"
      >
        Skip to content
      </a>
      <header
        className="sticky top-0 z-10 border-b bg-background"
        onKeyDown={(event) => {
          if (event.key !== "Escape" || !menu) return;
          setMenu(false);
          button.current?.focus();
        }}
      >
        <div className="flex h-14 items-center gap-2 px-2 md:gap-4 md:px-5">
          <Button
            ref={button}
            variant="ghost"
            size="icon"
            className="lg:hidden"
            aria-label="Pages"
            aria-expanded={menu}
            aria-controls="docs-menu"
            onClick={() => setMenu(!menu)}
          >
            {menu ? <XIcon size={20} aria-hidden="true" /> : <ListIcon size={20} aria-hidden="true" />}
          </Button>
          <Link href="/docs" className="flex items-center gap-2.5 rounded-md text-md font-semibold">
            <Logo />
            <span className="max-sm:sr-only">Rushwork</span>
            <span className="font-normal text-muted max-md:hidden">Documentation</span>
          </Link>
          <DocsSearch />
          <div className="max-md:hidden">
            <ThemeSwitch />
          </div>
          <Link href="/" className="shrink-0 rounded-md px-2 py-2.5 font-medium max-sm:hidden">
            Open Studio
          </Link>
        </div>
        <div
          id="docs-menu"
          hidden={!menu}
          className="max-h-[calc(100dvh-56px)] overflow-y-auto border-t px-2 pt-4 lg:hidden"
        >
          <DocsTree items={items} shown={menu} onChoose={() => setMenu(false)} />
          <div className="flex items-center justify-between border-t py-3 pl-3">
            <Link href="/" className="rounded-md py-2.5 font-medium">
              Open Studio
            </Link>
            <ThemeSwitch />
          </div>
        </div>
      </header>
      <div className={cn("flex flex-1", menu && "max-lg:hidden")}>
        <div className="w-[288px] shrink-0 border-r max-lg:hidden">
          <div className="sticky top-14 max-h-[calc(100dvh-56px)] overflow-y-auto px-3 pt-6 pb-4">
            <DocsTree items={items} />
          </div>
        </div>
        <main id="content" tabIndex={-1} className="flex min-w-0 flex-1 flex-col outline-none">
          {children}
        </main>
      </div>
    </div>
  );
}
