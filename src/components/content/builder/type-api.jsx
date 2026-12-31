"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";

import { Example } from "@/components/content/builder/inspector";
import { TypeHeader } from "@/components/content/builder/type-header";
import { SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CopyButton } from "@/components/ui/copy-button";
import { CopyRow } from "@/components/ui/copy-row";
import { Select } from "@/components/ui/select";
import { TextLink } from "@/components/ui/text-link";
import { exampleContent, exampleEntry, exampleQuery } from "@/lib/api-answer";
import { byKey } from "@/lib/shapes";
import { listed } from "@/lib/type-changes";
import { typePath } from "@/lib/types";

const ROOT = "/delivery/v1";
const ADDRESSES = {
  collection: ({ key }) => [
    ["Many entries", `${ROOT}/content/${key}`],
    ["One entry", `${ROOT}/content/${key}/the-address-of-the-entry`],
  ],
  single: ({ key }) => [["The entry", `${ROOT}/single/${key}`]],
};

/** What websites get of a type. `shown` is it as `chosen` has it, and `forms` are all the choices as `[value, name]`. */
export function TypeApi({ project, base, type, shown, types, language, schema, forms, chosen }) {
  const router = useRouter();
  const at = typePath(base, type);
  const names = byKey(types);
  const component = type.kind === "component";
  const active = shown.fields.filter(({ retired, retired_at }) => !retired && !retired_at);
  const hidden = active.filter(({ settings }) => settings?.private).map(({ name }) => name);
  const text = active.find(({ shape, settings }) => shape.kind === "rich_text" && !settings?.private);
  const indexed = active.filter(({ settings }) => settings?.filter && !settings.private);
  const mayChange = project.permissions.includes("types.manage") && project.state === "active" && !type.archived_at;

  return (
    <>
      <TypeHeader base={base} type={type} current="api" description="This is what websites get." />
      {forms.length > 0 && (
        <div className="border-t px-edge py-5">
          <div className="max-w-80">
            <Select
              key={chosen}
              label="Which form"
              name="of"
              defaultValue={chosen}
              options={forms}
              onChange={({ target }) => router.push(`${at}/api?of=${target.value}`)}
            />
          </div>
        </div>
      )}
      {!component && (
        <SettingsGroup title="Addresses" description="With an API key that may read this environment.">
          {ADDRESSES[type.kind](type).map(([name, path]) => (
            <CopyRow key={path} name={name} value={`GET ${path}`} copied={path} />
          ))}
        </SettingsGroup>
      )}
      <SettingsGroup
        title="Answer"
        description={
          hidden.length
            ? `An example. ${listed(hidden)} ${hidden.length > 1 ? "are" : "is"} private, so ${hidden.length > 1 ? "they are" : "it is"} not here.`
            : component
              ? "An example of this part, as it stands inside of an entry."
              : "An example. The values are placeholders."
        }
      >
        <div className="flex flex-col gap-3">
          <Example
            label={component ? "One part" : "One entry"}
            value={
              component ? { ...exampleContent(shown, names), _type: type.key } : exampleEntry(shown, names, language)
            }
          />
          {text && (
            <p className="text-sm text-muted">
              {text.shape.form && text.shape.form !== "earlier"
                ? `${text.name} has blocks in the form that Editor.js uses.`
                : `${text.name} has the earlier form, without checklists, pictures and tables.`}{" "}
              {mayChange && <TextLink href={`${at}?field=${text.id}&tab=API`}>Choose what websites get</TextLink>}
            </p>
          )}
        </div>
      </SettingsGroup>
      {type.kind === "collection" && (
        <SettingsGroup
          title="Filter and sort"
          description={
            indexed.length
              ? "These fields are prepared for it. Most others work too, and take longer with many entries."
              : "No field is prepared for it. Most work without that, and take longer with many entries."
          }
        >
          {indexed.map((field) => (
            <CopyRow key={field.id ?? field.key} name={field.name} value={exampleQuery(field)} />
          ))}
          {!indexed.length && (
            <p className="text-muted">
              Turn on Filter and sort under API in the settings of a field that websites look for.{" "}
              <TextLink href="/docs/build/fetch-content#filter-and-sort">How filters work</TextLink>
            </p>
          )}
        </SettingsGroup>
      )}
      <SettingsGroup title="JSON Schema" description="Draft 2020-12, for checking content in your own programs.">
        <div className="flex flex-col gap-3">
          <p className="text-muted">Describes what a website gets. Private fields are not in it.</p>
          <div className="flex flex-wrap gap-3">
            <CopyButton text={JSON.stringify(schema, null, 2)}>Copy JSON Schema</CopyButton>
            {!component && project.permissions.includes("content.read") && (
              <Button asChild>
                <Link href={`${base}/explorer?address=${type.kind === "single" ? "single" : "entries"}`}>
                  Try it in the explorer
                </Link>
              </Button>
            )}
          </div>
        </div>
      </SettingsGroup>
    </>
  );
}
