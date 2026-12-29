"use client";

import { useRef } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CaretDownIcon, MagnifyingGlassIcon } from "@phosphor-icons/react";

import { EntryState } from "@/components/content/publish";
import { entryTitle } from "@/components/content/reference";
import { WaitsForReview } from "@/components/content/workflow";
import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowAction, RowLink, RowName } from "@/components/ui/row-actions";
import { TextLink } from "@/components/ui/text-link";
import { Day, When } from "@/components/ui/when";
import { languageName } from "@/lib/languages";
import { useQuestions } from "@/lib/questions";
import { byKey } from "@/lib/shapes";

const COLUMNS = [
  { name: "Title", width: "w-[36%] @max-3xl:w-auto" },
  { name: "State", wide: true },
  { name: "Type", wide: true },
  { name: "Languages", wide: true },
  { name: "Changed", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

/** The address of this list with other filters. Empty ones are left out. */
const at = (base, filters) => {
  const query = new URLSearchParams(Object.entries(filters).filter(([, value]) => value));
  return `${base}/content${query.size ? `?${query}` : ""}`;
};

const STATES = [
  ["", "Every state"],
  ["draft", "Draft"],
  ["changed", "Live, with changes"],
  ["live", "Live"],
  ["review", "Waiting for review"],
];

function Filter({ label, name, value, options, go }) {
  return (
    <div className="relative">
      <select
        name={name}
        aria-label={label}
        defaultValue={value ?? ""}
        onChange={() => go()}
        className="h-9 appearance-none rounded-md bg-subtle pr-8 pl-3 font-medium max-md:h-11 max-md:text-lg pointer-coarse:h-11"
      >
        {options.map(([option, text]) => (
          <option key={option} value={option}>
            {text}
          </option>
        ))}
      </select>
      <CaretDownIcon
        size={14}
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-muted"
      />
    </div>
  );
}

function Filters({ base, types, filters }) {
  const router = useRouter();
  const form = useRef(null);
  const go = (event) => {
    event?.preventDefault();
    const { type, state = "", q } = Object.fromEntries(new FormData(form.current));
    router.push(at(base, { type, state, q: q.trim(), deleted: filters.deleted }));
  };
  return (
    <form ref={form} role="search" onSubmit={go} className="flex flex-wrap gap-3 px-4 pb-5 md:px-8">
      <Filter
        label="Type"
        name="type"
        value={filters.type}
        go={go}
        options={[["", "Every type"], ...types.map(({ key, name }) => [key, name])]}
      />
      {!filters.deleted && <Filter label="State" name="state" value={filters.state} go={go} options={STATES} />}
      <div className="relative min-w-40 flex-1 sm:max-w-80">
        <MagnifyingGlassIcon
          size={16}
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-muted"
        />
        <input
          name="q"
          type="search"
          aria-label="Search titles"
          placeholder="Search titles"
          defaultValue={filters.q ?? ""}
          className="h-9 w-full rounded-md border border-transparent bg-subtle pr-3 pl-9 outline-none placeholder:text-muted focus:border-control focus-visible:outline-none max-md:h-11 max-md:text-lg pointer-coarse:h-11"
        />
      </div>
      <Button type="submit" size="compact">
        Search
      </Button>
    </form>
  );
}

function Nothing({ project, base, types, filters }) {
  const may = (permission) => project.permissions.includes(permission) && project.state === "active";
  if (filters.after) return <p className="px-4 py-6 text-muted md:px-8">There is nothing older than this.</p>;
  if (filters.q || filters.type || filters.state) {
    return (
      <p className="flex flex-wrap items-center gap-3 px-4 py-6 text-muted md:px-8">
        {filters.q ? `No title has "${filters.q}" in it.` : "There is no such entry."}
        <TextLink href={at(base, { deleted: filters.deleted })}>Show every entry</TextLink>
      </p>
    );
  }
  if (filters.deleted) return <p className="px-4 py-6 text-muted md:px-8">Nothing was deleted in the last 30 days.</p>;
  const [text, to, words] = types.length
    ? [
        "Nothing is written yet. An entry is one piece of content, such as an article or a product.",
        may("content.create") && `${base}/content/new`,
        "Write the first entry",
      ]
    : [
        "There is no content type yet. A type says which fields its entries have, so it comes first.",
        may("types.manage") && `${base}/types/new`,
        "Create a content type",
      ];
  return (
    <div className="flex max-w-[664px] flex-col items-start gap-5 px-4 py-6 md:px-8">
      <p className="text-muted">{text}</p>
      {to && (
        <Button asChild variant="primary">
          <Link href={to}>{words}</Link>
        </Button>
      )}
    </div>
  );
}

export function Entries({ project, base, types: all, entries, more, filters }) {
  const { news, setNews, act } = useQuestions();
  const names = byKey(all);
  const types = all.filter(({ kind }) => kind !== "component");
  const may = (permission) => project.permissions.includes(permission) && project.state === "active";

  async function restore(entry) {
    const problem = await act("POST", `${base}/entries/${entry.id}/restore`, {
      done: () => `${entryTitle(entry)} is back.`,
    });
    if (problem) setNews({ tone: "danger", text: problem });
  }

  return (
    <>
      <News news={news} />
      <PageHeader
        title={filters.deleted ? "Deleted content" : "Content"}
        description={
          filters.deleted
            ? "Deleted entries are kept for 30 days. After that they are erased for good."
            : "Everything written in this project, the last change first."
        }
      >
        <div className="flex flex-wrap gap-3">
          <Button asChild>
            <Link href={at(base, { deleted: filters.deleted ? "" : "true" })}>
              {filters.deleted ? "Back to content" : "Deleted"}
            </Link>
          </Button>
          {!filters.deleted && types.length > 0 && may("content.create") && (
            <Button asChild variant="primary">
              <Link href={`${base}/content/new${filters.type ? `?type=${filters.type}` : ""}`}>New entry</Link>
            </Button>
          )}
        </div>
      </PageHeader>
      {types.length > 0 && <Filters key={JSON.stringify(filters)} base={base} types={types} filters={filters} />}
      <Section>
        {entries.length ? (
          <DataTable
            label={filters.deleted ? "Deleted content" : "Content"}
            columns={
              filters.deleted
                ? COLUMNS.with(1, { name: "Type", wide: true })
                    .with(2, { name: "Languages", wide: true })
                    .with(3, { name: "Erased on", wide: true })
                    .toSpliced(4, 1)
                : COLUMNS
            }
            rows={entries.map((entry) => {
              const href = `${base}/content/${entry.id}`;
              const type = names[entry.type]?.name;
              const written = entry.languages.map(languageName).join(", ");
              const when = entry.erase_at ? <Day at={entry.erase_at} /> : <When at={entry.changed_at} />;
              return {
                id: entry.id,
                cells: [
                  <RowName key="title" href={href} name={entryTitle(entry)}>
                    <NarrowOnly>
                      {!entry.erase_at && (
                        <>
                          <EntryState state={entry.state} />, {entry.review_asked && "waiting for review, "}
                        </>
                      )}
                      {type}, {when}
                    </NarrowOnly>
                  </RowName>,
                  ...(filters.deleted
                    ? []
                    : [
                        <span key="state" className="flex flex-col items-start gap-1">
                          <EntryState state={entry.state} />
                          {entry.review_asked && <WaitsForReview />}
                        </span>,
                      ]),
                  type,
                  <span key="languages" className="text-muted">
                    {written}
                  </span>,
                  <span key="changed" className="text-muted">
                    {when}
                    {!entry.erase_at && entry.changed_by && (
                      <span className="block text-sm wrap-anywhere">{entry.changed_by}</span>
                    )}
                  </span>,
                  filters.deleted && may("content.delete") ? (
                    <RowAction key="restore" aria-label={`Restore ${entryTitle(entry)}`} onClick={() => restore(entry)}>
                      Restore
                    </RowAction>
                  ) : (
                    <RowLink key="open" href={href} label={`Open ${entryTitle(entry)}`}>
                      Open
                    </RowLink>
                  ),
                ],
              };
            })}
          />
        ) : (
          <Nothing project={project} base={base} types={types} filters={filters} />
        )}
      </Section>
      {(more || filters.after) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-4 py-5 md:px-8">
          {filters.after && (
            <Button asChild>
              <Link href={at(base, { ...filters, after: "" })}>Newest</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={at(base, { ...filters, after: entries.at(-1).id })}>Older</Link>
            </Button>
          )}
        </nav>
      )}
    </>
  );
}

/** Which type the new entry has. */
export function ChooseType({ base, types }) {
  return (
    <>
      <PageHeader title="New entry" description="What do you want to write?" />
      <Section>
        <ul className="divide-y">
          {types.map(({ key, name, description }) => (
            <li
              key={key}
              className="relative flex items-center justify-between gap-4 px-4 py-3 hover:bg-subtle md:px-8"
            >
              <RowName href={`${base}/content/new?type=${key}`} name={name} under={description} />
            </li>
          ))}
        </ul>
      </Section>
    </>
  );
}
