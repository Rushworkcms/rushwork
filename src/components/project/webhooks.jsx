"use client";

import Link from "next/link";

import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { Environment, Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { useNews } from "@/lib/news";

const COLUMNS = [
  { name: "Webhook", width: "w-[44%] @max-3xl:w-auto" },
  { name: "State", wide: true },
  { name: "Environment", wide: true },
  { name: "Last delivered", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const OFF = {
  person: ["muted", "Off"],
  gone: ["warning", "Off: the address wants no more messages"],
  failing: ["warning", "Off: messages kept failing"],
};

export function WebhookState({ off }) {
  const [tone, words] = off ? OFF[off] : ["success", "On"];
  return <Status tone={tone}>{words}</Status>;
}

export function Webhooks({ project, base, webhooks }) {
  const [news] = useNews();
  const add = project.state === "active" && (
    <Button asChild variant="primary">
      <Link href={`${base}/webhooks/new`}>Add webhook</Link>
    </Button>
  );
  return (
    <>
      <News news={news} />
      <PageHeader
        title="Webhooks"
        description="Rushwork sends a signed message to your address when something changes here."
      >
        {webhooks.length > 0 && add}
      </PageHeader>
      <Section>
        {webhooks.length ? (
          <DataTable
            label="Webhooks"
            columns={COLUMNS}
            rows={webhooks.map(({ id, name, url, environment, off, worked_at }) => ({
              id,
              cells: [
                <RowName key="name" href={`${base}/webhooks/${id}`} name={name} under={url} mono>
                  <NarrowOnly>
                    <WebhookState off={off} />
                  </NarrowOnly>
                </RowName>,
                <WebhookState key="state" off={off} />,
                <Environment key="environment" kind={environment} />,
                worked_at ? <When key="worked" at={worked_at} /> : "Nothing yet",
                <RowLink key="open" href={`${base}/webhooks/${id}`} label={`Open ${name}`}>
                  Open
                </RowLink>,
              ],
            }))}
          />
        ) : (
          <div className="flex max-w-[664px] flex-col items-start gap-5 px-4 py-6 md:px-8">
            <p className="text-muted">
              No webhook yet. Add one if a program of yours should act on changes, such as a website that builds its
              pages again after something is published.
            </p>
            {add}
          </div>
        )}
      </Section>
    </>
  );
}
