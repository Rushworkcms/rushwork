"use client";

import Link from "next/link";

import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { useNews } from "@/lib/news";

const COLUMNS = [
  { name: "Person", width: "w-[36%] @max-3xl:w-auto" },
  { name: "Role", wide: true },
  { name: "Two-step codes", wide: true },
  { name: "Joined", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function Members({ project, base, members, more, later }) {
  const [news] = useNews();
  return (
    <>
      <News news={news} />
      <PageHeader title="Members" description={`Everyone who can open ${project.name}, and what they may do.`}>
        {project.permissions.includes("members.invite") && (
          <Button asChild variant="primary">
            <Link href={`${base}/invitations`}>Invite people</Link>
          </Button>
        )}
      </PageHeader>
      <Section>
        <DataTable
          label="Members"
          columns={COLUMNS}
          rows={members.map(({ id, name, email, role, two_step, joined_at }) => ({
            id,
            cells: [
              <RowName key="name" initial href={`${base}/members/${id}`} name={name} under={email}>
                <NarrowOnly>
                  {role}, two-step codes {two_step ? "on" : "off"}
                </NarrowOnly>
              </RowName>,
              role,
              <Status key="codes" tone={two_step ? "success" : "warning"}>
                {two_step ? "On" : "Off"}
              </Status>,
              <When key="joined" at={joined_at} />,
              <RowLink key="open" href={`${base}/members/${id}`} label={`Open ${name}`}>
                Open
              </RowLink>,
            ],
          }))}
        />
      </Section>
      {(more || later) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-4 py-5 md:px-8">
          {later && (
            <Button asChild>
              <Link href={`${base}/members`}>First page</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={`${base}/members?after=${members.at(-1).id}`}>Next page</Link>
            </Button>
          )}
        </nav>
      )}
    </>
  );
}
