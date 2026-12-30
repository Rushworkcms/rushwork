"use client";

import Link from "next/link";

import { OtherEnvironments, split } from "@/components/project/other-environments";
import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowName, RowOpen } from "@/components/ui/row-actions";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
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
  { name: "Ownership", wide: true },
  { name: "Connection", wide: true },
  { name: "Last check", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const reading = (count, kind) => `${count} more ${count === 1 ? "website reads" : "websites read"} ${kind}.`;

export function Websites({ project, base, websites, environment, open }) {
  const [news] = useNews();
  const [here, others] = split(websites, environment);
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
        {here.length > 0 && add}
      </PageHeader>
      <Section>
        {here.length ? (
          <DataTable
            label="Websites"
            columns={COLUMNS}
            rows={here.map((website) => {
              const { id, host, readable, name, main, checked_at } = website;
              const under = [readable, name, main && "Main website"].filter(Boolean).join(". ");
              const [tone, word] = websiteStatus(website);
              const [answerTone, answer] = websiteAnswer(website);
              return {
                id,
                open: id === open,
                cells: [
                  <RowName key="name" href={`${base}/websites/${id}`} open={id === open} name={host} under={under}>
                    <NarrowOnly>{word}</NarrowOnly>
                  </RowName>,
                  <Status key="state" tone={tone}>
                    {word}
                  </Status>,
                  <Status key="answer" tone={answerTone}>
                    {answer}
                  </Status>,
                  checked_at ? <When key="checked" at={checked_at} /> : "Not yet",
                  <RowOpen key="open" list={`${base}/websites`} id={id} name={host} open={id === open} />,
                ],
              };
            })}
          />
        ) : (
          <div className="flex max-w-edge-600 flex-col items-start gap-5 px-edge py-6">
            <p className="text-muted">
              {others.length ? `No website reads ${environment} yet.` : "No website yet."} Add one when its pages load
              content in the browser of a visitor. A website that loads content on its own server needs only a secret
              API key.
            </p>
            {add}
          </div>
        )}
      </Section>
      {websites.length > 0 && (
        <OtherEnvironments base={base} environment={environment} others={others} words={reading}>
          {environment === "development" && "A page on http://localhost needs no entry here."}
        </OtherEnvironments>
      )}
      {here.some(({ readable }) => readable) && (
        <p className="px-edge pb-4 text-sm text-muted">
          A name with letters outside a to z is stored in the form that starts with xn--, so a lookalike letter cannot
          hide.
        </p>
      )}
    </>
  );
}
