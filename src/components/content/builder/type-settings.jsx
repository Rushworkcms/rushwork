"use client";

import Link from "next/link";

import { Band, TypeHeader } from "@/components/content/builder/type-header";
import { News, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Facts } from "@/components/ui/facts";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { count } from "@/lib/count";
import { leaveNews } from "@/lib/news";
import { useQuestions } from "@/lib/questions";
import { formWords } from "@/lib/shapes";

const entriesOf = (number) => count(number, "entry", "entries");

function Details({ base, type, component, onDone }) {
  return (
    <Form
      method="PATCH"
      path={`${base}/types/${type.id}`}
      words={{ ...formWords("type"), plural: formWords("type").name }}
      className="max-w-[480px] gap-5"
      prepare={({ needs_review, ...values }) =>
        component ? values : { ...values, needs_review: needs_review === "yes" }
      }
      onDone={(_, { name }) => onDone(name)}
    >
      <FormField as={Field} label="Name" name="name" defaultValue={type.name} />
      {type.kind === "collection" && (
        <FormField
          as={Field}
          label="Name for several, optional"
          name="plural"
          hint="It stands above the list of entries."
          defaultValue={type.plural ?? ""}
        />
      )}
      <FormField as={Field} label="Description, optional" name="description" defaultValue={type.description} />
      {!component && (
        <FormField
          as={Field}
          label="Page on the website, optional"
          hint="For previews, such as /articles/{slug}. {slug}, {id} and {language} are filled in."
          name="preview_path"
          defaultValue={type.preview_path ?? ""}
        />
      )}
      {!component && (
        <CheckRow
          name="needs_review"
          value="yes"
          label="Needs a review"
          why="Somebody else has to approve an entry before it goes to production."
          defaultChecked={type.needs_review}
        />
      )}
      <SubmitButton working="Saving..." className="self-start">
        Save details
      </SubmitButton>
    </Form>
  );
}

function UsedBy({ base, uses, component }) {
  const { types, websites, keys, apps } = uses;
  if (!types.length && !websites.length && !keys && !apps) return <p className="text-muted">Nothing uses it yet.</p>;
  return (
    <>
      {types.map(({ key, name, field, field_name }) => (
        <SettingsItem
          key={`${key} ${field}`}
          name={name}
          text={`Content type. Its field ${field_name} ${component ? "holds" : "links to"} this one.`}
        >
          <Button asChild size="compact">
            <Link href={`${base}/types/${key}`} aria-label={`Open ${name}`}>
              Open
            </Link>
          </Button>
        </SettingsItem>
      ))}
      {websites.map(({ host, environment }) => (
        <SettingsItem key={host} name={host} text={`Website. It reads ${environment}.`}>
          <Button asChild size="compact">
            <Link href={`${base}/websites`} aria-label={`Open the websites, for ${host}`}>
              Open
            </Link>
          </Button>
        </SettingsItem>
      ))}
      {keys > 0 && <SettingsItem name="API keys" text={`${count(keys, "API key")} can read content.`} />}
      {apps > 0 && <SettingsItem name="Apps" text={`${count(apps, "app")} can read content.`} />}
    </>
  );
}

export function TypeSettings({ project, base, type, draft, uses }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions();
  const mayChange = project.permissions.includes("types.manage") && project.state === "active";
  const component = type.kind === "component";
  const api = `${base}/types/${type.id}`;
  const { name, entries } = type;
  const lost = draft ? ` and the draft with ${count(draft.changes.length, "change")} is closed` : "";
  const keep = entries ? ` Websites still get the ${entriesOf(entries)}.` : "";

  async function reopen() {
    const problem = await act("POST", `${api}/reopen`, { done: () => `${name} is open again.` });
    if (problem) setNews({ tone: "danger", text: problem });
  }

  return (
    <>
      <News news={news} />
      <TypeHeader
        base={base}
        type={type}
        current="settings"
        description={type.version ? `Development uses version ${type.version}.` : "Nothing is published yet."}
      />
      {type.archived_at && (
        <Band
          tone="archived"
          actions={
            mayChange && (
              <Button size="compact" onClick={reopen}>
                Reopen type
              </Button>
            )
          }
        >
          This type is archived. Nobody can create new entries.{keep}
        </Band>
      )}
      <SettingsGroup title="Details" description="Saved at once. They are not part of a draft.">
        {mayChange && !type.archived_at ? (
          <Details
            key={type.changed_at}
            {...{ base, type, component }}
            onDone={(name) => {
              setNews(`${name} is saved.`);
              router.refresh();
            }}
          />
        ) : (
          <Facts
            rows={[
              ["Name", name],
              ["Name for several", type.plural],
              ["Description", type.description],
              ["Page on the website", type.preview_path],
              ["Needs a review", !component && (type.needs_review ? "Yes" : "No")],
            ].filter(([, value]) => value)}
          />
        )}
      </SettingsGroup>
      <SettingsGroup title="Used by" description="These stop working if the type is gone.">
        <UsedBy {...{ base, uses, component }} />
      </SettingsGroup>
      {mayChange && !component && !type.archived_at && (
        <SettingsGroup title="Archive" description="For a type you no longer need.">
          {asking === "archive" ? (
            <Question
              title={`Archive ${name}?`}
              text={`Nobody can create new entries${lost ? `,${lost}` : ""}.${keep} You can reopen the type at any time.`}
              yes="Archive type"
              working="Archiving..."
              onNo={close}
              onYes={() =>
                act("POST", `${api}/archive`, {
                  explain: ({ code }) => code === "type_archived" && "Somebody archived it already. Reload the page.",
                  done: () => `${name} is archived.`,
                })
              }
            />
          ) : (
            <SettingsItem
              name={`Archive ${name}`}
              text={`Nobody can create new entries.${entries ? ` The ${entriesOf(entries)} ${entries === 1 ? "stays, and websites still get it" : "stay, and websites still get them"}.` : ""}`}
            >
              <Button onClick={(event) => ask("archive", event)}>Archive type</Button>
            </SettingsItem>
          )}
        </SettingsGroup>
      )}
      {mayChange && (
        <SettingsGroup title="Delete" description="Only for a type without entries.">
          {asking === "delete" ? (
            <Question
              title={`Delete ${name}?`}
              text="Its fields, its versions and its draft are gone for good. This cannot be undone."
              yes="Delete type"
              working="Deleting..."
              onNo={close}
              onYes={() =>
                act("DELETE", api, {
                  explain: ({ code, message }) => ["in_use", "has_entries"].includes(code) && message,
                  done: () => {
                    leaveNews(`The type ${name} is deleted.`);
                    router.push(`${base}/types`);
                  },
                })
              }
            />
          ) : (
            <SettingsItem
              name={`Delete ${name}`}
              text={
                entries
                  ? `It has ${entriesOf(entries)}. Delete ${entries === 1 ? "it" : "them"} first${type.archived_at ? "" : ", or archive the type"}.`
                  : uses.types.length
                    ? "Another type has a field that uses it. Change that field first."
                    : component
                      ? "Nothing uses it."
                      : "It has no entries."
              }
            >
              {!entries && !uses.types.length && (
                <Button variant="danger" onClick={(event) => ask("delete", event)}>
                  Delete type
                </Button>
              )}
            </SettingsItem>
          )}
        </SettingsGroup>
      )}
    </>
  );
}
