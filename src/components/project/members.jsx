"use client";

import Link from "next/link";

import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowName, RowOpen } from "@/components/ui/row-actions";
import { Status } from "@/components/ui/status";
import { Day, SeenOn } from "@/components/ui/when";
import { useNews } from "@/lib/news";

const COLUMNS = [
  { name: "Person", width: "w-[36%] @max-3xl:w-auto" },
  { name: "Role", wide: true },
  { name: "Two-step codes", wide: true },
  { name: "Joined", wide: true },
  { name: "Last activity", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function Members({ project, base, members, more, later, open }) {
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
          rows={members.map(({ id, name, email, role, two_step, joined_at, seen_on }) => ({
            id,
            open: id === open,
            cells: [
              <RowName key="name" initial href={`${base}/members/${id}`} open={id === open} name={name} under={email}>
                <NarrowOnly>
                  {role}, two-step codes {two_step ? "on" : "off"}. Last activity:{" "}
                  {seen_on ? <SeenOn day={seen_on} /> : "not yet"}
                </NarrowOnly>
              </RowName>,
              role,
              <Status key="codes" tone={two_step ? "success" : "warning"}>
                {two_step ? "On" : "Off"}
              </Status>,
              <Day key="joined" at={joined_at} />,
              seen_on ? (
                <SeenOn key="seen" day={seen_on} />
              ) : (
                <span key="seen" className="text-muted">
                  Not yet
                </span>
              ),
              <RowOpen key="open" list={`${base}/members`} id={id} name={name} open={id === open} />,
            ],
          }))}
        />
      </Section>
      <p className="px-edge py-4 text-sm text-muted">
        Last activity is the day someone last opened this project. It says nothing about other projects.
      </p>
      {(more || later) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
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
