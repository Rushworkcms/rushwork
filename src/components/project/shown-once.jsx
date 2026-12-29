"use client";

import { PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CopyRow } from "@/components/ui/copy-row";

/** A secret, shown once. It exists only in the memory of this page. `groups` are `{ title, description, rows }`. */
export function ShownOnce({ title, description, groups, saved, onSaved }) {
  return (
    <>
      <PageHeader title={title} description={description} />
      {groups.map((group) => (
        <SettingsGroup key={group.title} title={group.title} description={group.description}>
          {group.rows.map((row) => (
            <CopyRow key={row.name} {...row} />
          ))}
        </SettingsGroup>
      ))}
      <Section>
        <div className="px-4 py-5 md:px-8 md:py-6">
          <Button variant="primary" onClick={onSaved}>
            {saved}
          </Button>
        </div>
      </Section>
    </>
  );
}
