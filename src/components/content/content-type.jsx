"use client";

import { useState } from "react";

import { FieldForm } from "@/components/content/field-form";
import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { moved, OrderedRows } from "@/components/ui/order";
import { Question } from "@/components/ui/question";
import { Day } from "@/components/ui/when";
import { leaveNews } from "@/lib/news";
import { useQuestions } from "@/lib/questions";
import { active, byKey, formWords, KINDS, TYPE_KINDS } from "@/lib/shapes";

/** What a person wants to know about a field without opening it. */
function about({ shape, required, localized }, names) {
  const inside = [...(shape.types ?? []), ...(shape.components ?? []), shape.component].filter(Boolean);
  return [
    KINDS[shape.kind]?.[0] ?? shape.kind,
    inside.length > 0 && inside.map((key) => names[key]?.name ?? key).join(" or "),
    shape.many && "several",
    required && "needed to publish",
    localized && "different in each language",
  ]
    .filter(Boolean)
    .join(", ");
}

export function ContentType({ project, base, type, types }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions();
  const [fields, setFields] = useState(type.fields);
  const names = byKey(types);
  const mayChange = project.permissions.includes("types.manage") && project.state === "active";
  const shown = fields.filter(active);
  const retired = fields.filter((field) => !active(field));
  const component = type.kind === "component";

  const saved = (data, text) => {
    setFields(data.fields);
    setNews(text);
    close();
    router.refresh();
  };

  async function move(from, to) {
    const before = fields;
    const next = [...moved(shown, from, to), ...retired];
    setFields(next);
    const problem = await act("POST", `${base}/types/${type.id}/order`, {
      body: { fields: next.map(({ id }) => id) },
      explain: (error) =>
        error.code === "changed_meanwhile" && "Someone changed the fields while this page was open. Reload the page.",
      done: () => undefined,
    });
    if (!problem) return;
    setFields(before);
    setNews({ tone: "danger", text: problem });
  }

  async function retire(field, now) {
    const problem = await act("POST", `${base}/fields/${field.id}/${now ? "retire" : "restore"}`, {
      done: (data) => {
        setFields(data.fields);
        return now
          ? `${field.name} is retired. You can bring it back below.`
          : `${field.name} is back, with its values.`;
      },
    });
    if (problem && !now) setNews({ tone: "danger", text: problem });
    return problem;
  }

  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/types`}>All content types</BackLink>
      <PageHeader
        title={type.name}
        description={
          <>
            {TYPE_KINDS[type.kind][0]}, <span className="font-mono">{type.key}</span> in the API. {type.description}
          </>
        }
      />
      <SettingsGroup
        title="Fields"
        description="Editors see them in this order. A change reaches staging and production only with a release."
      >
        <div>
          {shown.length > 0 ? (
            <OrderedRows
              label="Fields"
              disabled={!mayChange}
              onMove={move}
              rows={shown.map((field) => ({
                id: field.id,
                name: field.name,
                content: (
                  <span className="block py-1">
                    <span className="font-medium wrap-anywhere">{field.name}</span>{" "}
                    <span className="font-mono text-sm wrap-anywhere text-muted">{field.key}</span>
                    <span className="block text-sm text-muted">{about(field, names)}</span>
                  </span>
                ),
                actions: mayChange && (
                  <>
                    <Button
                      size="compact"
                      aria-label={`Change ${field.name}`}
                      aria-expanded={asking === field.id}
                      onClick={(event) => (asking === field.id ? close() : ask(field.id, event))}
                    >
                      Change
                    </Button>
                    <Button
                      variant="ghost"
                      size="compact"
                      aria-label={`Retire ${field.name}`}
                      aria-expanded={asking === `retire ${field.id}`}
                      onClick={(event) => ask(`retire ${field.id}`, event)}
                    >
                      Retire
                    </Button>
                  </>
                ),
                below:
                  asking === field.id ? (
                    <div className="border-t py-5">
                      <FieldForm
                        base={base}
                        type={type}
                        types={types}
                        field={field}
                        onCancel={close}
                        onDone={(data, name) => saved(data, `${name} is saved.`)}
                      />
                    </div>
                  ) : asking === `retire ${field.id}` ? (
                    <div className="border-t py-4">
                      <Question
                        title={`Retire ${field.name}?`}
                        text="Editors stop seeing it at once, and so do websites of development. Staging and production keep it until the next release. What was written there is kept, and you can bring it back."
                        yes="Retire field"
                        working="Retiring..."
                        onNo={close}
                        onYes={() => retire(field, true)}
                      />
                    </div>
                  ) : null,
              }))}
            />
          ) : (
            <p className="text-muted">
              No field yet.{" "}
              {component ? "" : "Start with a text field for the title. It names the entries in every list."}
            </p>
          )}
          {mayChange &&
            (asking === "add" ? (
              <div className="pt-6">
                <h3 className="mb-5 text-lg font-medium">Add a field</h3>
                <FieldForm
                  key={fields.length}
                  base={base}
                  type={type}
                  types={types}
                  onCancel={close}
                  onDone={(data, name) => saved(data, `${name} is added.`)}
                />
              </div>
            ) : (
              <Button
                variant={asking ? "secondary" : "primary"}
                className="mt-5"
                onClick={(event) => ask("add", event)}
              >
                Add field
              </Button>
            ))}
        </div>
      </SettingsGroup>
      {retired.length > 0 && (
        <SettingsGroup
          title="Retired fields"
          description="Hidden from editors. Staging and production stop getting them with a release. Their values are kept."
        >
          {retired.map((field) => (
            <SettingsItem
              key={field.id}
              name={field.name}
              text={
                <>
                  <span className="font-mono text-sm">{field.key}</span>, retired on <Day at={field.retired_at} />
                </>
              }
            >
              {mayChange && (
                <Button aria-label={`Bring back ${field.name}`} onClick={() => retire(field, false)}>
                  Bring back
                </Button>
              )}
            </SettingsItem>
          ))}
        </SettingsGroup>
      )}
      {mayChange && (
        <>
          <SettingsGroup title="Details" description="The API name stays the same.">
            <Form
              method="PATCH"
              path={`${base}/types/${type.id}`}
              words={formWords("type")}
              className="max-w-[480px] gap-5"
              prepare={({ needs_review, ...values }) => ({ ...values, needs_review: needs_review === "yes" })}
              onDone={(_, { name }) => {
                setNews(`${name} is saved.`);
                router.refresh();
              }}
            >
              <FormField as={Field} label="Name" name="name" defaultValue={type.name} />
              <FormField as={Field} label="Description, optional" name="description" defaultValue={type.description} />
              {!component && (
                <FormField
                  as={Field}
                  label="Path on the website, optional"
                  hint="For previews, such as /articles/{slug}. {id} and {language} work too."
                  name="preview_path"
                  defaultValue={type.preview_path ?? ""}
                />
              )}
              {!component && (
                <CheckRow
                  name="needs_review"
                  value="yes"
                  label="Needs a review"
                  why="Someone other than the writer has to approve a version before it goes to production."
                  defaultChecked={type.needs_review}
                />
              )}
              <SubmitButton working="Saving..." variant="secondary" className="self-start">
                Save details
              </SubmitButton>
            </Form>
          </SettingsGroup>
          <SettingsGroup title="Delete" description="Only while nothing uses it.">
            {asking === "delete" ? (
              <Question
                title={`Delete the type ${type.name}?`}
                text="Its fields are gone for good. This cannot be undone."
                yes="Delete type"
                working="Deleting..."
                onNo={close}
                onYes={() =>
                  act("DELETE", `${base}/types/${type.id}`, {
                    explain: (error) => ["in_use", "has_entries"].includes(error.code) && error.message,
                    done: () => {
                      leaveNews(`The type ${type.name} is deleted.`);
                      router.push(`${base}/types`);
                    },
                  })
                }
              />
            ) : (
              <SettingsItem
                name="Delete this type"
                text={
                  type.entries
                    ? `It has ${type.entries} ${type.entries === 1 ? "entry" : "entries"}.`
                    : "It has no entries."
                }
              >
                {!type.entries && (
                  <Button variant="danger" onClick={(event) => ask("delete", event)}>
                    Delete type
                  </Button>
                )}
              </SettingsItem>
            )}
          </SettingsGroup>
        </>
      )}
    </>
  );
}
