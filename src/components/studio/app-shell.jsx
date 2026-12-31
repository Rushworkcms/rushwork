"use client";

import { Fragment, useRef, useState } from "react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { ListIcon, SidebarSimpleIcon, XIcon } from "@phosphor-icons/react";

import { Logo } from "@/components/brand/logo";
import { Cross } from "@/components/layout/cross";
import { AccountMenu, AccountRows } from "@/components/studio/account-menu";
import { EnvironmentPicker } from "@/components/studio/environment-picker";
import { currentPage, projectNavigation, topNavigation } from "@/components/studio/navigation";
import { ProjectPicker } from "@/components/studio/project-picker";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";

/** `still` is for the sidebar: its rows share the height of the window, so it never scrolls. */
function Navigation({ groups, current, narrow = false, still = false, onChoose }) {
  return (
    <nav aria-label="Main" className={cn("flex flex-col", !still && "gap-0.5", narrow && "w-10")}>
      {groups.map((group) => (
        <Fragment key={group.name ?? ""}>
          {group.name && (
            <p
              className={cn(
                "px-[11px] text-xs text-muted",
                still ? "h-(--group) pt-[calc(var(--group)-19px)] leading-[15px]" : "pt-4 pb-1.5 first:pt-1",
              )}
            >
              <span className={cn(narrow && "sr-only")}>{group.name}</span>
            </p>
          )}
          {group.pages.map(({ href, name, icon: Icon }) => (
            <Link
              key={href}
              href={href}
              onClick={onChoose}
              aria-current={href === current?.href ? "page" : undefined}
              title={narrow ? name : undefined}
              className={cn(
                "flex items-center gap-3 rounded-md px-[11px] font-medium text-muted transition-colors duration-[120ms] hover:bg-subtle hover:text-foreground focus-visible:-outline-offset-2 aria-[current=page]:bg-subtle aria-[current=page]:text-foreground",
                still ? "h-(--row-height)" : "min-h-11",
              )}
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

/** The server reads this again for the next page, so nothing jumps while it loads. */
const remember = (name, value) => {
  document.cookie = `rushwork_${name}=${value}; path=/; max-age=31536000; samesite=lax`;
};

/** What the choice of an environment means on the pages that follow it. They are below the project. */
const SHOWS = "Lists show only this environment.";
const FOLLOW = {
  websites: SHOWS,
  api: "This page is about this environment.",
  keys: SHOWS,
  explorer: "Requests read this environment.",
  webhooks: SHOWS,
  content: "The states compare with this environment.",
};

/** With `project`, the navigation shows its pages, and `projects` fills the picker. */
export function AppShell({ startNarrow, startLayout, person, project, projects, environment, children }) {
  const groups = project ? projectNavigation(project) : topNavigation(person);
  const path = usePathname();
  const current = currentPage(groups, path);
  const part = path.split("/")[3];
  // An entry shows every environment at once. Only the list follows the choice.
  const follows = project && Object.hasOwn(FOLLOW, part ?? "") && (part !== "content" || path === current?.href);
  const [narrow, setNarrow] = useState(startNarrow);
  const [layout, setLayout] = useState(startLayout);
  const [menu, setMenu] = useState(false);
  const router = useRouter();
  const menuButton = useRef(null);

  function toggleSidebar() {
    remember("sidebar", narrow ? "wide" : "narrow");
    setNarrow(!narrow);
  }

  function chooseLayout(value) {
    remember("layout", value);
    setLayout(value);
    // The server decides whether a list is read for the space beside its details.
    router.refresh();
  }

  function closeWithEscape(event) {
    if (event.key !== "Escape" || !menu) return;
    setMenu(false);
    menuButton.current?.focus();
  }

  return (
    <div
      data-layout={layout}
      className={cn(
        "grid min-h-dvh",
        narrow ? "sidebar:grid-cols-[64px_minmax(0,1fr)]" : "sidebar:grid-cols-[248px_minmax(0,1fr)]",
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
          "sticky top-0 flex h-dvh flex-col border-r bg-sidebar px-3 pb-2 still-rows no-sidebar:hidden",
          // The open account menu is wider than the folded sidebar.
          narrow && "has-data-[state=open]:z-10",
        )}
      >
        <Link href="/" className="flex h-14 shrink-0 items-center gap-2.5 rounded-md px-1.5 text-md font-semibold">
          <Logo />
          <span className={cn(narrow && "sr-only")}>Rushwork</span>
        </Link>
        <div className="flex-1">
          <Navigation groups={groups} current={current} narrow={narrow} still />
        </div>
        <div>
          <AccountMenu person={person} narrow={narrow} layout={layout} onLayout={chooseLayout} />
        </div>
      </aside>

      <div className="flex min-w-0 flex-col">
        <header>
          <div className="relative flex h-14 items-center gap-2 border-b px-2 md:pr-6 md:pl-3">
            <Cross className="-bottom-1.5 -left-1.5 no-sidebar:hidden" />
            <Button
              variant="ghost"
              size="icon"
              className="no-sidebar:hidden"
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
              className="sidebar:hidden"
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
                <ProjectPicker project={project} {...projects} />
                <span aria-hidden="true" className="text-muted max-md:hidden">
                  /
                </span>
                {follows && (
                  <>
                    <EnvironmentPicker
                      base={`/projects/${project.slug}`}
                      environments={project.environments}
                      chosen={environment}
                      text={FOLLOW[part]}
                      mayOpen={project.permissions.includes("websites.read")}
                    />
                    <span aria-hidden="true" className="text-muted max-md:hidden">
                      /
                    </span>
                  </>
                )}
                <span className="px-1 max-md:hidden">{current?.name}</span>
              </>
            ) : (
              <span className="px-2 font-medium">{current?.name ?? "Rushwork"}</span>
            )}
          </div>

          <div id="phone-menu" hidden={!menu} onKeyDown={closeWithEscape} className="border-b p-2 sidebar:hidden">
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

        <main id="content" tabIndex={-1} className="page-edge flex flex-1 flex-col outline-none">
          {children}
        </main>
      </div>
    </div>
  );
}
