import Link from "next/link";

import { AlonePart, PageTitle } from "@/components/layout/beside";
import { Cross } from "@/components/layout/cross";
import { Note } from "@/components/ui/note";
import { TextLink } from "@/components/ui/text-link";

export function PageHeader({ title, description, children }) {
  return (
    <div className="flex flex-wrap items-start justify-between gap-4 px-edge pt-6 pb-5 md:pt-7 md:pb-6">
      <div className="flex max-w-[640px] flex-col gap-1.5">
        <PageTitle>{title}</PageTitle>
        {description && <p className="text-muted">{description}</p>}
      </div>
      {children}
    </div>
  );
}

/** Above the title of a page that belongs to another page. The header begins behind it, so it has to lie on top. */
export function BackLink({ href, children }) {
  return (
    <AlonePart>
      <p className="relative -mb-3 px-edge pt-5">
        <TextLink href={href} className="inline-flex min-h-6 items-center text-sm">
          {children}
        </TextLink>
      </p>
    </AlonePart>
  );
}

/** Pages of one part, right under its header. `current` is the address of the open one. */
export function Tabs({ label, current, tabs }) {
  return (
    <nav aria-label={label} className="flex gap-1 overflow-x-auto px-[calc(var(--edge)-8px)]">
      {tabs.map(([href, name]) => (
        <Link
          key={href}
          href={href}
          aria-current={href === current ? "page" : undefined}
          className="flex min-h-11 shrink-0 items-center border-b-2 border-transparent px-2 font-medium text-muted hover:text-foreground focus-visible:-outline-offset-2 aria-[current=page]:border-foreground aria-[current=page]:text-foreground"
        >
          {name}
        </Link>
      ))}
    </nav>
  );
}

/** One guide line from the sidebar edge to the window edge. */
export function Section({ children }) {
  return (
    <section className="relative border-t">
      <Cross className="-top-1.5 -left-1.5 no-sidebar:hidden" />
      {children}
    </section>
  );
}

/** One group of settings: what it is about at the left, its items at the right, or below when there is less room. */
export function SettingsGroup({ title, description, children }) {
  return (
    <Section>
      <div className="grid gap-x-12 gap-y-5 px-edge pt-5 pb-6 md:pt-6 md:pb-7 @3xl:grid-cols-[240px_minmax(0,1fr)]">
        <div className="flex flex-col gap-2">
          <h2 className="text-lg leading-[1.4] font-medium">{title}</h2>
          <p className="text-muted">{description}</p>
        </div>
        <div className="max-w-[960px] min-w-0 divide-y [&>*]:py-3.5 [&>*:first-child]:pt-0 [&>*:last-child]:pb-0">
          {children}
        </div>
      </div>
    </Section>
  );
}

/** Name and one sentence at the left, the control at the right. On phones the control moves below. */
export function SettingsItem({ name, text, children }) {
  return (
    <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3 max-md:flex-col max-md:items-stretch">
      <div className="min-w-0 md:flex-[1_1_220px]">
        <h3 className="font-medium break-words">{name}</h3>
        <p className="text-muted">{text}</p>
      </div>
      {children && <div className="md:max-w-full md:flex-none">{children}</div>}
    </div>
  );
}

/** The result of the last action, above the page title. */
export function Saved({ children }) {
  return (
    <div role="status" className="empty:hidden">
      {children && <div className="border-b px-edge py-3.5">{children}</div>}
    </div>
  );
}

/** What just happened: a sentence, or `{ tone, text }` for a problem. */
export function News({ news }) {
  const { tone, text } = typeof news === "object" && news?.tone ? news : { tone: "success", text: news };
  return (
    <Saved>
      {text && (
        <Note role={tone === "danger" ? "alert" : undefined} tone={tone}>
          {text}
        </Note>
      )}
    </Saved>
  );
}
