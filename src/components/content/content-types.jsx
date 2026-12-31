"use client";

import { useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CircleDashedIcon } from "@phosphor-icons/react";

import { BackLink, News, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { State as Blank } from "@/components/layout/state";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton, useProblem } from "@/components/ui/form";
import { Select } from "@/components/ui/select";
import { Status } from "@/components/ui/status";
import { TextLink } from "@/components/ui/text-link";
import { Filter, SearchField } from "@/components/ui/toolbar";
import { When } from "@/components/ui/when";
import { count } from "@/lib/count";
import { leaveNews, useNews } from "@/lib/news";
import { active, formWords, keyOf, TYPE_KINDS } from "@/lib/shapes";
import { typePath } from "@/lib/types";

const COLUMNS = [
  { name: "Name", width: "w-[20%] @max-3xl:w-auto" },
  { name: "Kind", wide: true },
  { name: "Fields", wide: true },
  { name: "Entries", wide: true },
  { name: "Development uses", wide: true },
  { name: "State", wide: true },
  { name: "Changed", wide: true },
];
const STATES = { "": "Every state", draft: "Has a draft", published: "Published", archived: "Archived" };

const inTypes = (types, key) =>
  types.filter(({ fields }) =>
    fields.some((field) => active(field) && [field.shape.component, field.shape.components].flat().includes(key)),
  ).length;

function State({ state, draft }) {
  if (state === "archived") return <Status tone="archived">Archived</Status>;
  if (state === "published") return <Status tone="success">Published</Status>;
  return (
    <span className="inline-flex items-center gap-2 align-top">
      <CircleDashedIcon size={16} className="shrink-0 text-muted" aria-hidden="true" />
      {draft ? `Draft, ${count(draft.changes, "change")}` : "Not published"}
    </span>
  );
}

export function ContentTypes({ project, base, types, drafts }) {
  const [news] = useNews();
  const [filters, setFilters] = useState({});
  const form = useRef(null);
  const manages = project.permissions.includes("types.manage");
  const mayChange = manages && project.state === "active";
  const draftOf = Object.fromEntries(drafts.map((draft) => [draft.type_id, draft]));

  const rows = types.map((type) => {
    const draft = draftOf[type.id];
    const state = type.archived_at ? "archived" : draft || !type.version ? "draft" : "published";
    return { type, draft, state };
  });
  const word = (filters.q ?? "").trim().toLowerCase();
  const found = rows.filter(
    ({ type, state }) =>
      (!filters.kind || type.kind === filters.kind) &&
      (!filters.state || state === filters.state) &&
      [type.name, type.key, type.plural ?? ""].some((text) => text.toLowerCase().includes(word)),
  );

  const create = mayChange && (
    <Button asChild variant="primary">
      <Link href={`${base}/types/new`}>Create type</Link>
    </Button>
  );
  if (!types.length) {
    return (
      <>
        <News news={news} />
        <Blank
          title="No content type yet"
          text={`A content type says which fields an entry has, such as a title and a text. ${mayChange ? "Create one, then write the first entry." : "Somebody whose role may change types creates the first one."}`}
        >
          {create}
        </Blank>
      </>
    );
  }
  return (
    <>
      <News news={news} />
      <PageHeader
        title="Content types"
        description={
          manages
            ? "A type says which fields its entries have. You work on a draft, look at what will change, then publish it to development. Staging and production get it with a release."
            : "A type says which fields its entries have. Your role can look at types, but not change them."
        }
      >
        {create}
      </PageHeader>
      <form
        ref={form}
        role="search"
        onSubmit={(event) => event.preventDefault()}
        onChange={() => setFilters(Object.fromEntries(new FormData(form.current)))}
        className="flex flex-wrap gap-3 px-edge pb-5"
      >
        <Filter
          label="Kind"
          name="kind"
          options={[["", "Every kind"], ...Object.entries(TYPE_KINDS).map(([kind, [name]]) => [kind, name])]}
        />
        <Filter label="State" name="state" options={Object.entries(STATES)} />
        <SearchField label="Search content types" name="q" maxLength={80} />
      </form>
      <Section>
        {found.length > 0 ? (
          <DataTable
            label="Content types"
            columns={COLUMNS}
            rows={found.map(({ type, draft, state }) => {
              const { id, key, name, kind, fields, entries, version } = type;
              const [word] = TYPE_KINDS[kind];
              const number = fields.filter(active).length;
              const uses = `${kind === "component" ? "In" : ""} ${count(inTypes(types, key), "type")}`.trim();
              const used = kind === "component" ? uses : entries;
              return {
                id,
                cells: [
                  <div key="name" className="min-w-0">
                    <TextLink href={typePath(base, type)} className="font-medium wrap-anywhere">
                      {name}
                    </TextLink>
                    <span className="block font-mono text-sm wrap-anywhere text-muted">{key}</span>
                    <NarrowOnly>
                      {word}, {count(number, "field")},{" "}
                      {kind === "component" ? uses.toLowerCase() : count(entries, "entry", "entries")}
                    </NarrowOnly>
                    <span className="mt-1 block text-sm @3xl:hidden">
                      <State state={state} draft={draft} />
                    </span>
                  </div>,
                  word,
                  number,
                  used,
                  version ? `Version ${version}` : <span className="text-muted">Nothing yet</span>,
                  <State key="state" state={state} draft={draft} />,
                  <When key="changed" at={draft?.changed_at ?? type.changed_at} />,
                ],
              };
            })}
          />
        ) : (
          <div className="flex flex-col items-start gap-4 px-edge py-6">
            <p className="text-muted">
              {word ? `No content type has "${filters.q.trim()}" in its name.` : "No content type is like that."}
            </p>
            <Button
              onClick={() => {
                form.current.reset();
                setFilters({});
              }}
            >
              Show every type
            </Button>
          </div>
        )}
      </Section>
    </>
  );
}

const RESERVED = "Rushwork uses this name itself. Choose a different one, such as new_item.";

/** The API name follows the name, so a problem of the one that was sent must not stay under another one. */
function KeyField({ sent, ...props }) {
  const problem = useProblem(props.name);
  return <Field problem={props.value === sent ? problem : undefined} {...props} />;
}

export function NewType({ base, types }) {
  const router = useRouter();
  const [kind, setKind] = useState("collection");
  const [key, setKey] = useState("");
  const [own, setOwn] = useState(false);
  const [sent, setSent] = useState(null);
  const copied = useRef(false);
  // A component has no address and no page, so it starts only from another component.
  const offered = types.filter((type) => (type.kind === "component") === (kind === "component"));
  return (
    <>
      <BackLink href={`${base}/types`}>All content types</BackLink>
      <PageHeader
        title="Create a content type"
        description="You add its fields in the next step. Nothing reaches a website before you publish."
      />
      <Form
        path={`${base}/types`}
        className="gap-0"
        words={{ ...formWords("type"), plural: formWords("type").name }}
        prepare={({ copy_of, ...values }) => {
          setSent(values.key);
          copied.current = Boolean(copy_of);
          return { ...values, ...(copy_of && { copy_of }) };
        }}
        explain={(error) => {
          if (error.code === "too_many") return error.message;
          if (error.fields?.key === "invalid_key" && key === "new") return { name: "key", text: RESERVED };
          return error.fields?.copy_of && { name: "copy_of", text: "This type no longer exists. Choose another one." };
        }}
        onDone={(type) => {
          leaveNews(`${type.name} is ready. Now ${copied.current ? "look at" : "add"} its fields.`);
          router.push(typePath(base, type));
          router.refresh();
          return "leaving";
        }}
      >
        <SettingsGroup title="Kind" description="This cannot be changed later.">
          <fieldset>
            <legend className="sr-only">Kind</legend>
            {Object.entries(TYPE_KINDS).map(([value, [name, why]]) => (
              <CheckRow
                key={value}
                type="radio"
                name="kind"
                value={value}
                label={name}
                why={why}
                defaultChecked={value === "collection"}
                onChange={() => setKind(value)}
              />
            ))}
          </fieldset>
        </SettingsGroup>
        <SettingsGroup title="Name" description="For editors, and for websites.">
          <div className="flex max-w-[480px] flex-col gap-5">
            <FormField
              as={Field}
              label="Name"
              name="name"
              hint={kind === "collection" ? "One entry, such as Product." : undefined}
              autoFocus
              onChange={({ target }) => !own && setKey(keyOf(target.value))}
            />
            {kind === "collection" && (
              <FormField
                as={Field}
                label="Name for several, optional"
                name="plural"
                hint="Such as Products. It stands above the list of entries."
              />
            )}
            <KeyField
              sent={sent}
              label="API name"
              name="key"
              hint="What websites use for this type. It cannot be changed later."
              value={key}
              spellCheck={false}
              autoCapitalize="none"
              className="font-mono"
              onChange={({ target }) => {
                setOwn(target.value !== "");
                setKey(target.value);
              }}
            />
            <FormField as={Field} label="Description, optional" name="description" />
          </div>
        </SettingsGroup>
        {offered.length > 0 && (
          <SettingsGroup title="Start with" description="You can change everything afterwards.">
            <div className="max-w-[480px]">
              <Select
                key={kind === "component" ? "component" : "type"}
                label="Fields"
                name="copy_of"
                hint="A copy takes the fields and their settings, not the entries."
                options={[["", "No fields"], ...offered.map(({ id, name }) => [id, `A copy of ${name}`])]}
              />
            </div>
          </SettingsGroup>
        )}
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
