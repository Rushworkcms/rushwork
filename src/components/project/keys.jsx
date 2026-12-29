"use client";

import Link from "next/link";

import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { Environment, Status } from "@/components/ui/status";
import { Day, When } from "@/components/ui/when";
import { useNews } from "@/lib/news";

const COLUMNS = [
  { name: "Key", width: "w-[32%] @max-3xl:w-auto" },
  { name: "Kind", wide: true },
  { name: "Environment", wide: true },
  { name: "Last used", wide: true },
  { name: "Ends", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];
const SOON = 14 * 86_400_000;

/** `now` comes from the server, so both sides draw the same. */
export function Keys({ project, base, keys, now }) {
  const [news] = useNews();
  const mayCreate = project.permissions.includes("keys.manage") && project.state === "active";
  const create = mayCreate && (
    <Button asChild variant="primary">
      <Link href={`${base}/keys/new`}>Create key</Link>
    </Button>
  );
  const ends = (at) => {
    if (!at) return "No end date";
    const day = <Day at={at} />;
    return new Date(at) - now < SOON ? <Status tone="warning">{day}</Status> : day;
  };
  return (
    <>
      <News news={news} />
      <PageHeader
        title="API keys"
        description="Your websites send a key to read published content from one environment."
      >
        {keys.length > 0 && create}
      </PageHeader>
      <Section>
        {keys.length ? (
          <DataTable
            label="API keys"
            columns={COLUMNS}
            rows={keys.map(({ id, name, kind, shown, environment, last_used_at, ends_at }) => ({
              id,
              cells: [
                <RowName key="name" href={`${base}/keys/${id}`} name={name} under={shown} mono>
                  <NarrowOnly>
                    {kind === "secret" ? "Secret" : "Public"}, {environment},{" "}
                    {ends_at ? <>ends {ends(ends_at)}</> : "no end date"}
                  </NarrowOnly>
                </RowName>,
                kind === "secret" ? "Secret" : "Public",
                <Environment key="environment" kind={environment} />,
                last_used_at ? <When key="used" at={last_used_at} /> : "Never used",
                <span key="ends">{ends(ends_at)}</span>,
                <RowLink key="open" href={`${base}/keys/${id}`} label={`Open ${name}`}>
                  Open
                </RowLink>,
              ],
            }))}
          />
        ) : (
          <div className="flex max-w-[664px] flex-col items-start gap-5 px-4 py-6 md:px-8">
            <p className="text-muted">
              No key yet, so nothing outside Rushwork can read this project. Create one for each website or program.
              Then you can stop one without stopping the others.
            </p>
            {create}
          </div>
        )}
      </Section>
      {keys.some(({ kind }) => kind === "public") && (
        <p className="max-w-[784px] px-4 py-4 text-sm text-muted md:px-8">
          The website list protects your visitors, not a public key. Anyone can copy a public key from your pages and
          use it elsewhere, so it can only read published content.
        </p>
      )}
    </>
  );
}
