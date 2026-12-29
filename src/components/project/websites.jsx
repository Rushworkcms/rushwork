"use client";

import Link from "next/link";

import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { Environment, Status } from "@/components/ui/status";
import { useNews } from "@/lib/news";

export function websiteStatus({ state, missing_since }) {
  if (state === "verified") return missing_since ? ["warning", "Record not found"] : ["success", "Verified"];
  if (state === "taken") return ["danger", "Used by another project"];
  if (state === "ended") return ["danger", "Ownership ended"];
  return ["wait", "Waiting for the record"];
}

const ANSWERS = {
  true: ["success", "Answers"],
  false: ["warning", "Does not answer"],
  null: ["muted", "Not checked yet"],
};
export const websiteAnswer = ({ answers }) => ANSWERS[answers];

const COLUMNS = [
  { name: "Website", width: "w-[34%] @max-3xl:w-auto" },
  { name: "Environment", wide: true },
  { name: "Ownership", wide: true },
  { name: "Connection", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function Websites({ project, base, websites }) {
  const [news] = useNews();
  const mayAdd = project.permissions.includes("websites.manage") && project.state === "active";
  const add = mayAdd && (
    <Button asChild variant="primary">
      <Link href={`${base}/websites/new`}>Add website</Link>
    </Button>
  );
  return (
    <>
      <News news={news} />
      <PageHeader
        title="Websites"
        description={`The websites whose pages may read content from ${project.name} in the browser.`}
      >
        {websites.length > 0 && add}
      </PageHeader>
      <Section>
        {websites.length ? (
          <DataTable
            label="Websites"
            columns={COLUMNS}
            rows={websites.map((website) => {
              const { id, host, readable, environment } = website;
              const [tone, word] = websiteStatus(website);
              const [answerTone, answer] = websiteAnswer(website);
              return {
                id,
                cells: [
                  <RowName key="name" href={`${base}/websites/${id}`} name={host} under={readable}>
                    <NarrowOnly>
                      {word}, {environment}
                    </NarrowOnly>
                  </RowName>,
                  <Environment key="environment" kind={environment} />,
                  <Status key="state" tone={tone}>
                    {word}
                  </Status>,
                  <Status key="answer" tone={answerTone}>
                    {answer}
                  </Status>,
                  <RowLink key="open" href={`${base}/websites/${id}`} label={`Open ${host}`}>
                    Open
                  </RowLink>,
                ],
              };
            })}
          />
        ) : (
          <div className="flex max-w-[664px] flex-col items-start gap-5 px-4 py-6 md:px-8">
            <p className="text-muted">
              No website yet. Add one when its pages load content in the browser of a visitor. A website that loads
              content on its own server needs only a secret API key.
            </p>
            {add}
          </div>
        )}
      </Section>
      {websites.some(({ readable }) => readable) && (
        <p className="px-4 py-4 text-sm text-muted md:px-8">
          A name with letters outside a to z is stored in the form that starts with xn--, so a lookalike letter cannot
          hide.
        </p>
      )}
    </>
  );
}
