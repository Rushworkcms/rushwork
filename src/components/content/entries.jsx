"use client";

import Link from "next/link";

import { EntryState } from "@/components/content/publish";
import { entryTitle } from "@/components/content/reference";
import { WaitsForReview } from "@/components/content/workflow";
import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowAction, RowLink, RowName } from "@/components/ui/row-actions";
import { TextLink } from "@/components/ui/text-link";
import { Filter, SearchField, Toolbar, withFilters } from "@/components/ui/toolbar";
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

const at = (base, filters) => withFilters(`${base}/content`, filters);

const STATES = [
  ["", "Every state"],
  ["draft", "Draft"],
  ["changed", "Live, with changes"],
  ["live", "Live"],
  ["review", "Waiting for review"],
];

function Filters({ base, types, filters }) {
  return (
    <Toolbar at={(values) => at(base, { ...values, deleted: filters.deleted })}>
      <Filter
        label="Type"
        name="type"
        value={filters.type}
        options={[["", "Every type"], ...types.map(({ key, name }) => [key, name])]}
      />
      {!filters.deleted && <Filter label="State" name="state" value={filters.state} options={STATES} />}
      <SearchField label="Search titles" name="q" defaultValue={filters.q ?? ""} />
    </Toolbar>
  );
}

function Nothing({ project, base, types, filters }) {
  const may = (permission) => project.permissions.includes(permission) && project.state === "active";
  if (filters.after) return <p className="px-edge py-6 text-muted">There is nothing older than this.</p>;
  if (filters.q || filters.type || filters.state) {
    return (
      <p className="flex flex-wrap items-center gap-3 px-edge py-6 text-muted">
        {filters.q ? `No title has "${filters.q}" in it.` : "There is no such entry."}
        <TextLink href={at(base, { deleted: filters.deleted })}>Show every entry</TextLink>
      </p>
    );
  }
  if (filters.deleted) return <p className="px-edge py-6 text-muted">Nothing was deleted in the last 30 days.</p>;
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
    <div className="flex max-w-edge-600 flex-col items-start gap-5 px-edge py-6">
      <p className="text-muted">{text}</p>
      {to && (
        <Button asChild variant={types.length ? undefined : "primary"}>
          <Link href={to}>{words}</Link>
        </Button>
      )}
    </div>
  );
}

export function Entries({ project, base, types: all, entries, more, filters, environment }) {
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
      {!filters.deleted && entries.length > 0 && (
        <p role="status" className="px-edge py-4 text-sm text-muted">
          The states compare with {environment}.
          {environment !== "production" && " Where production has something newer, that counts."}
        </p>
      )}
      {(more || filters.after) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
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
            <li key={key} className="relative flex items-center justify-between gap-4 px-edge py-3 hover:bg-subtle">
              <RowName href={`${base}/content/new?type=${key}`} name={name} under={description} />
            </li>
          ))}
        </ul>
      </Section>
    </>
  );
}
