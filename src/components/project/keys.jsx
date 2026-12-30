"use client";

import Link from "next/link";

import { OtherEnvironments, split } from "@/components/project/other-environments";
import { ApiHeader } from "@/components/project/api-header";
import { News, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowName, RowOpen } from "@/components/ui/row-actions";
import { Status } from "@/components/ui/status";
import { Day, When } from "@/components/ui/when";
import { perMinute } from "@/lib/key-limits";
import { useNews } from "@/lib/news";

const COLUMNS = [
  { name: "Key", width: "w-[32%] @max-3xl:w-auto" },
  { name: "Kind", wide: true },
  { name: "Requests a minute", wide: true },
  { name: "Last used", wide: true },
  { name: "Ends", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];
const SOON = 14 * 86_400_000;

const opening = (count, kind) => `${count} more ${count === 1 ? "key opens" : "keys open"} ${kind}.`;

/** `now` comes from the server, so both sides draw the same. */
export function Keys({ project, base, keys, environment, now, open }) {
  const [news] = useNews();
  const [here, others] = split(keys, environment);
  const mayCreate = project.permissions.includes("keys.manage") && project.state === "active";
  const create = mayCreate && (
    <Button asChild variant="primary">
      <Link href={`${base}/keys/new`}>Create key</Link>
    </Button>
  );
  const soon = (at) => at && new Date(at) - now < SOON;
  const ends = (at) => {
    if (!at) return "No end date";
    const day = <Day at={at} />;
    return soon(at) ? <Status tone="warning">{day}</Status> : day;
  };
  // Beside the details of a key there is less room.
  const fits = (_, index) => !open || COLUMNS[index].name !== "Requests a minute";
  return (
    <>
      <News news={news} />
      <ApiHeader project={project} base={base} current="keys">
        {here.length > 0 && create}
      </ApiHeader>
      <Section>
        {here.length ? (
          <DataTable
            label="API keys"
            columns={COLUMNS.filter(fits)}
            rows={here.map(({ id, name, kind, shown, per_minute, last_used_at, ends_at }) => ({
              id,
              open: id === open,
              cells: [
                <RowName key="name" href={`${base}/keys/${id}`} open={id === open} name={name} under={shown} mono>
                  <NarrowOnly>
                    {kind === "secret" ? "Secret" : "Public"}, up to {perMinute(per_minute)} a minute
                    {soon(ends_at) && <>, ends {ends(ends_at)}</>}
                  </NarrowOnly>
                </RowName>,
                kind === "secret" ? "Secret" : "Public",
                `Up to ${perMinute(per_minute)}`,
                last_used_at ? <When key="used" at={last_used_at} /> : "Never used",
                <span key="ends">{ends(ends_at)}</span>,
                <RowOpen key="open" list={`${base}/keys`} id={id} name={name} open={id === open} />,
              ].filter(fits),
            }))}
          />
        ) : (
          <div className="flex max-w-edge-600 flex-col items-start gap-5 px-edge py-6">
            <p className="text-muted">
              {others.length
                ? `No key opens ${environment} yet, so nothing outside Rushwork can read it.`
                : "No key yet, so nothing outside Rushwork can read this project."}{" "}
              Create one for each website or program. Then you can stop one without stopping the others.
            </p>
            {create}
          </div>
        )}
      </Section>
      {keys.length > 0 && <OtherEnvironments base={base} environment={environment} others={others} words={opening} />}
      {here.some(({ kind }) => kind === "public") && (
        <p className="max-w-edge-720 px-edge pb-4 text-sm text-muted">
          The website list protects your visitors, not a public key. Anyone can copy a public key from your pages and
          use it elsewhere, so it can only read published content.
        </p>
      )}
    </>
  );
}
