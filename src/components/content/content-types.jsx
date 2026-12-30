"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { BackLink, News, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { leaveNews, useNews } from "@/lib/news";
import { active, formWords, keyOf, TYPE_KINDS } from "@/lib/shapes";

const COLUMNS = [
  { name: "Name", width: "w-[40%] @max-3xl:w-auto" },
  { name: "Kind", wide: true },
  { name: "Fields", wide: true },
  { name: "Entries", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function ContentTypes({ project, base, types }) {
  const [news] = useNews();
  const mayChange = project.permissions.includes("types.manage") && project.state === "active";
  const create = mayChange && (
    <Button asChild variant="primary">
      <Link href={`${base}/types/new`}>Create type</Link>
    </Button>
  );
  return (
    <>
      <News news={news} />
      <PageHeader
        title="Content types"
        description="A type says which fields its entries have. Components are parts that types share. Changes reach staging and production only with a release."
      >
        {types.length > 0 && create}
      </PageHeader>
      <Section>
        {types.length ? (
          <DataTable
            label="Content types"
            columns={COLUMNS}
            rows={types.map(({ id, key, name, kind, fields, entries }) => {
              const [word] = TYPE_KINDS[kind];
              const count = fields.filter(active).length;
              return {
                id,
                cells: [
                  <RowName key="name" href={`${base}/types/${key}`} name={name} under={key} mono>
                    <NarrowOnly>
                      {word}, {count} {count === 1 ? "field" : "fields"}
                    </NarrowOnly>
                  </RowName>,
                  word,
                  count,
                  kind === "component" ? <span className="text-muted">Used inside types</span> : entries,
                  <RowLink key="open" href={`${base}/types/${key}`} label={`Open ${name}`}>
                    Open
                  </RowLink>,
                ],
              };
            })}
          />
        ) : (
          <div className="flex max-w-edge-600 flex-col items-start gap-5 px-edge py-6">
            <p className="text-muted">
              No type yet. Start with what your website shows most, such as an article, and give it a title, an address
              and a text.
            </p>
            {create}
          </div>
        )}
      </Section>
    </>
  );
}

/** A name, and the API name that follows it until someone writes another one. */
export function NameAndKey({ what, autoFocus }) {
  const [key, setKey] = useState("");
  const [own, setOwn] = useState(false);
  return (
    <>
      <FormField
        as={Field}
        label="Name"
        name="name"
        autoFocus={autoFocus}
        onChange={({ target }) => !own && setKey(keyOf(target.value))}
      />
      <FormField
        as={Field}
        label="API name"
        name="key"
        hint={`What websites use for this ${what}. It cannot be changed later.`}
        value={key}
        spellCheck={false}
        autoCapitalize="none"
        className="font-mono"
        onChange={({ target }) => {
          setOwn(target.value !== "");
          setKey(target.value);
        }}
      />
    </>
  );
}

export function NewType({ base }) {
  const router = useRouter();
  return (
    <>
      <BackLink href={`${base}/types`}>All content types</BackLink>
      <PageHeader title="Create a content type" description="You add its fields in the next step." />
      <Form
        path={`${base}/types`}
        className="gap-0"
        words={formWords("type")}
        explain={(error) => error.code === "too_many" && error.message}
        onDone={({ key, name }) => {
          leaveNews(`${name} is ready. Now add its fields.`);
          router.push(`${base}/types/${key}`);
          router.refresh();
          return "leaving";
        }}
      >
        <SettingsGroup title="Kind" description="This cannot be changed later.">
          <Choice
            label="Kind"
            hideLabel
            name="kind"
            options={Object.entries(TYPE_KINDS).map(([kind, [name, hint]]) => [kind, name, hint])}
          />
        </SettingsGroup>
        <SettingsGroup title="Name" description="For editors, and for websites.">
          <div className="flex max-w-[480px] flex-col gap-5">
            <NameAndKey what="type" autoFocus />
            <FormField as={Field} label="Description, optional" name="description" />
          </div>
        </SettingsGroup>
        <Section>
          <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
            <SubmitButton working="Creating...">Create type</SubmitButton>
            <Button onClick={() => router.push(`${base}/types`)}>Cancel</Button>
          </div>
        </Section>
      </Form>
    </>
  );
}
