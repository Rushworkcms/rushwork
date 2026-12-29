"use client";

import { Fragment, useRef, useState } from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { ListIcon, SidebarSimpleIcon, XIcon } from "@phosphor-icons/react";

import { Logo } from "@/components/brand/logo";
import { Cross } from "@/components/layout/cross";
import { AccountMenu, AccountRows } from "@/components/studio/account-menu";
import { currentPage, projectNavigation, topNavigation } from "@/components/studio/navigation";
import { ProjectPicker } from "@/components/studio/project-picker";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";

function Navigation({ groups, current, narrow = false, onChoose }) {
  return (
    <nav aria-label="Main" className="flex flex-col gap-0.5">
      {groups.map((group) => (
        <Fragment key={group.name ?? ""}>
          {group.name && (
            <p className={cn("px-[11px] pt-4 pb-1.5 text-xs text-muted first:pt-1", narrow && "sr-only")}>
              {group.name}
            </p>
          )}
          {group.pages.map(({ href, name, icon: Icon }) => (
            <Link
              key={href}
              href={href}
              onClick={onChoose}
              aria-current={href === current?.href ? "page" : undefined}
              title={narrow ? name : undefined}
              className="flex min-h-10 items-center gap-3 rounded-md px-[11px] font-medium text-muted transition-colors duration-[120ms] hover:bg-subtle hover:text-foreground aria-[current=page]:bg-subtle aria-[current=page]:text-foreground max-md:min-h-11 pointer-coarse:min-h-11"
            >
              <Icon size={18} className="shrink-0" aria-hidden="true" />
              <span className={cn(narrow && "sr-only")}>{name}</span>
            </Link>
          ))}
        </Fragment>
      ))}
    </nav>
  );
}

/** With `project`, the navigation shows its pages, and `projects` fill the picker. */
export function AppShell({ startNarrow, person, project, projects, children }) {
  const groups = project ? projectNavigation(project) : topNavigation(person);
  const current = currentPage(groups, usePathname());
  const [narrow, setNarrow] = useState(startNarrow);
  const [menu, setMenu] = useState(false);
  const menuButton = useRef(null);

  function toggleSidebar() {
    document.cookie = `rushwork_sidebar=${narrow ? "wide" : "narrow"}; path=/; max-age=31536000; samesite=lax`;
    setNarrow(!narrow);
  }

  function closeWithEscape(event) {
    if (event.key !== "Escape" || !menu) return;
    setMenu(false);
    menuButton.current?.focus();
  }

  return (
    <div
      className={cn(
        "grid min-h-dvh",
        narrow ? "md:grid-cols-[64px_minmax(0,1fr)]" : "md:grid-cols-[248px_minmax(0,1fr)]",
      )}
    >
      <a
        href="#content"
        className="sr-only rounded-md bg-foreground px-4 py-3 font-medium text-background focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-10"
      >
        Skip to content
      </a>

      <aside
        className={cn(
          "sticky top-0 flex h-dvh flex-col border-r bg-sidebar px-3 pb-3 max-md:hidden",
          // The open account menu is wider than the folded sidebar.
          narrow && "has-data-[state=open]:z-10",
        )}
      >
        <Link href="/" className="flex h-14 items-center gap-2.5 rounded-md px-1.5 text-md font-semibold">
          <Logo />
          <span className={cn(narrow && "sr-only")}>Rushwork</span>
        </Link>
        <div className="min-h-0 flex-1 overflow-y-auto">
          <Navigation groups={groups} current={current} narrow={narrow} />
        </div>
        <div>
          <AccountMenu person={person} narrow={narrow} />
        </div>
      </aside>

      <div className="flex min-w-0 flex-col">
        <header>
          <div className="relative flex h-14 items-center gap-2 border-b px-2 md:pr-6 md:pl-3">
            <Cross className="-bottom-1.5 -left-1.5 max-md:hidden" />
            <Button
              variant="ghost"
              size="icon"
              className="max-md:hidden"
              aria-label="Wide sidebar"
              aria-pressed={!narrow}
              onClick={toggleSidebar}
            >
              <SidebarSimpleIcon size={18} aria-hidden="true" />
            </Button>
            <Button
              ref={menuButton}
              variant="ghost"
              size="icon"
              className="md:hidden"
              aria-label="Menu"
              aria-expanded={menu}
              aria-controls="phone-menu"
              onClick={() => setMenu(!menu)}
              onKeyDown={closeWithEscape}
            >
              {menu ? <XIcon size={20} aria-hidden="true" /> : <ListIcon size={20} aria-hidden="true" />}
            </Button>
            {project ? (
              <>
                <ProjectPicker project={project} projects={projects} />
                <span aria-hidden="true" className="text-muted max-md:hidden">
                  /
                </span>
                <span className="px-1 max-md:hidden">{current?.name}</span>
              </>
            ) : (
              <span className="px-2 font-medium">{current?.name ?? "Rushwork"}</span>
            )}
          </div>

          <div id="phone-menu" hidden={!menu} onKeyDown={closeWithEscape} className="border-b p-2 md:hidden">
            {project && (
              <Link
                href="/projects"
                className="mb-1 flex min-h-11 items-center rounded-md px-[11px] font-medium text-muted hover:bg-subtle"
              >
                All projects
              </Link>
            )}
            <Navigation groups={groups} current={current} onChoose={() => setMenu(false)} />
            <div className="mt-2 border-t pt-2">
              <AccountRows person={person} onChoose={() => setMenu(false)} />
            </div>
          </div>
        </header>

        <main id="content" tabIndex={-1} className="flex flex-1 flex-col outline-none">
          {children}
        </main>
      </div>
    </div>
  );
}
