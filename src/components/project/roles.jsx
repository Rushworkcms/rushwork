"use client";

import Link from "next/link";

import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { useNews } from "@/lib/news";

const COLUMNS = [
  { name: "Role", width: "w-[52%] @max-3xl:w-auto" },
  { name: "People", wide: true },
  { name: "Permissions", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function Roles({ project, base, roles }) {
  const [news] = useNews();
  const mayCreate = project.permissions.includes("roles.manage") && project.state === "active";
  return (
    <>
      <News news={news} />
      <PageHeader title="Roles" description="A role is a set of permissions. Everyone in the project has one.">
        {mayCreate && (
          <Button asChild variant="primary">
            <Link href={`${base}/roles/new`}>Create role</Link>
          </Button>
        )}
      </PageHeader>
      <Section>
        <DataTable
          label="Roles"
          columns={COLUMNS}
          rows={roles.map(({ id, name, description, owner, members, permissions }) => {
            const held = owner ? "All" : permissions.length;
            return {
              id,
              cells: [
                <RowName key="name" href={`${base}/roles/${id}`} name={name} under={description}>
                  <NarrowOnly>
                    {members} {members === 1 ? "person" : "people"}, permissions: {held}
                  </NarrowOnly>
                </RowName>,
                members,
                held,
                <RowLink key="open" href={`${base}/roles/${id}`} label={`Open ${name}`}>
                  Open
                </RowLink>,
              ],
            };
          })}
        />
      </Section>
      <p className="px-4 py-4 text-sm text-muted md:px-8">
        The Owner role cannot be changed or removed. Only owners archive, delete and restore a project.
      </p>
    </>
  );
}
