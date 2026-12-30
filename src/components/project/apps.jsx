"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { ShownOnce } from "@/components/project/shown-once";
import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckGroup, checkedValues } from "@/components/ui/check-group";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Facts } from "@/components/ui/facts";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { Day, When } from "@/components/ui/when";
import { confirmAt } from "@/lib/confirm";
import { PLACES } from "@/lib/environments";
import { leaveNews, useNews } from "@/lib/news";
import { PERMISSION_GROUPS } from "@/lib/permissions";
import { thingName } from "@/lib/problems";
import { useQuestions } from "@/lib/questions";

const COLUMNS = [
  { name: "App", width: "w-[44%] @max-3xl:w-auto" },
  { name: "Permissions", wide: true },
  { name: "Last used", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const WORDS = {
  ...thingName("app"),
  description: { too_long: ["Use at most 160 characters.", "Use a shorter description"] },
  permissions: {
    required: ["Choose at least one permission.", "Choose a permission"],
    not_for_apps: ["An app cannot have one of these.", "Choose other permissions"],
  },
  environments: {
    required: ["Choose at least one, or take the permission to publish away.", "Choose where it may publish"],
    unknown: ["This project does not have one of these any more. Reload the page.", "Choose other environments"],
  },
};

const count = (number) => (number === 1 ? "1 permission" : `${number} permissions`);
const used = (at) => (at ? <When at={at} /> : "Never");

export function Apps({ project, base, apps }) {
  const [news] = useNews();
  const add = project.state === "active" && (
    <Button asChild variant="primary">
      <Link href={`${base}/apps/new`}>Add app</Link>
    </Button>
  );
  return (
    <>
      <News news={news} />
      <PageHeader
        title="Apps"
        description="Programs that work in this project like a person with a small role, each with its own token."
      >
        {apps.length > 0 && add}
      </PageHeader>
      <Section>
        {apps.length ? (
          <DataTable
            label="Apps"
            columns={COLUMNS}
            rows={apps.map(({ id, name, token_start, permissions, last_used_at }) => ({
              id,
              cells: [
                <RowName key="name" href={`${base}/apps/${id}`} name={name} under={token_start} mono>
                  <NarrowOnly>
                    {count(permissions.length)}, last used: {used(last_used_at)}
                  </NarrowOnly>
                </RowName>,
                count(permissions.length),
                <span key="used">{used(last_used_at)}</span>,
                <RowLink key="open" href={`${base}/apps/${id}`} label={`Open ${name}`}>
                  Open
                </RowLink>,
              ],
            }))}
          />
        ) : (
          <div className="flex max-w-edge-600 flex-col items-start gap-5 px-edge py-6">
            <p className="text-muted">
              No app yet. Add one for a program that writes here, such as an import or a translation service. A website
              that only reads needs an API key instead.
            </p>
            {add}
          </div>
        )}
      </Section>
    </>
  );
}

function ShownToken({ created: { app, token }, project, onSaved }) {
  return (
    <ShownOnce
      title="Copy the token now"
      description="Rushwork keeps only a fingerprint of it, so nobody can show it again. If you lose it, make a new one."
      groups={[
        {
          title: app.name,
          description: `${count(app.permissions.length)} in this project.`,
          rows: [
            {
              name: "Token",
              text: "Keep it in the settings of your program or in a password manager. Whoever has it can do what this app may do.",
              value: token,
            },
          ],
        },
        {
          title: "Try it",
          description: "With the token in RUSHWORK_TOKEN.",
          rows: [
            {
              name: "Command",
              text: "It answers with the project and what the app may do.",
              value: `curl ${window.location.origin}/api/v1/projects/${project.slug} --header "Authorization: Bearer $RUSHWORK_TOKEN"`,
            },
          ],
        },
      ]}
      saved="I saved the token"
      onSaved={onSaved}
    />
  );
}

/** `publishes` is what the app already has. More than one of these can be missing or out of reach, and says why. */
function placesFor(project, publishes) {
  const live = project.permissions.includes("content.publish_production");
  return ["development", "staging", "production"].map((kind) => {
    const missing = !project.environments.some((environment) => environment.kind === kind);
    const refused = kind === "production" && !live && !publishes.includes(kind);
    return {
      value: kind,
      label: PLACES[kind],
      disabled: missing || refused,
      why: missing
        ? "This project has no staging."
        : refused
          ? "You may not publish there yourself, so you cannot give it."
          : kind === "production" && "What it publishes is on your live website at once.",
    };
  });
}

/** `mayHave` is what the person can give. What the app has beyond that is shown, and stays as it is. */
function AppFields({ app, mayHave, project }) {
  const publishes = app?.environments ?? ["development"];
  const has = app?.permissions ?? ["project.read"];
  const offered = PERMISSION_GROUPS.map(({ name, items }) => ({
    name,
    items: items.filter(([key]) => mayHave.includes(key) || has.includes(key)),
  })).filter(({ items }) => items.length);
  return (
    <>
      <SettingsGroup title="Name" description="It stands beside everything that the app writes.">
        <div className="flex max-w-[480px] flex-col gap-5">
          <FormField as={Field} label="App name" name="name" defaultValue={app?.name} autoFocus={!app} />
          <FormField as={Field} label="Description, optional" name="description" defaultValue={app?.description} />
        </div>
      </SettingsGroup>
      <SettingsGroup
        title="Permissions"
        description="Only what the program needs. You can give what your own role holds. Reviews, people, keys and settings stay with people."
      >
        <CheckGroup
          label="Permissions"
          name="permissions"
          chosen={has}
          options={offered.flatMap(({ items }) => items).map(([value, label]) => ({ value, label, detail: value }))}
        />
      </SettingsGroup>
      {offered.some(({ items }) => items.some(([key]) => key === "content.publish")) && (
        <SettingsGroup
          title="Where it may publish"
          description="Counts only with the permission to publish. A new app starts with development."
        >
          <CheckGroup
            label="Where it may publish"
            name="environments"
            chosen={publishes}
            options={placesFor(project, publishes)}
          />
        </SettingsGroup>
      )}
    </>
  );
}

const withChoices = (values) => ({
  ...values,
  permissions: checkedValues("permissions"),
  environments: checkedValues("environments"),
});
const tooMuch = (error) => ["more_than_you", "too_many"].includes(error.code) && error.message;

export function NewApp({ project, base, mayHave }) {
  const router = useRouter();
  const [created, setCreated] = useState(null);
  if (created) {
    return (
      <ShownToken
        created={created}
        project={project}
        onSaved={() => {
          router.push(`${base}/apps`);
          router.refresh();
        }}
      />
    );
  }
  return (
    <>
      <BackLink href={`${base}/apps`}>All apps</BackLink>
      <PageHeader title="Add an app" description="The next page shows its token once." />
      <Form
        path={`${base}/apps`}
        className="gap-0"
        words={WORDS}
        tooMany="new apps"
        prepare={withChoices}
        explain={(error) => {
          if (error.code === "step_up_required") window.location.assign(confirmAt(`${base}/apps/new`));
          return !error.retry_after_seconds && tooMuch(error);
        }}
        onDone={(created) => {
          setCreated(created);
          window.scrollTo(0, 0);
        }}
      >
        <AppFields {...{ mayHave, project }} />
        <Section>
          <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
            <SubmitButton working="Adding...">Add app</SubmitButton>
            <Button asChild>
              <Link href={`${base}/apps`}>Cancel</Link>
            </Button>
          </div>
        </Section>
      </Form>
    </>
  );
}

export function App({ project, base, app, mayHave, first }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions(first);
  const [created, setCreated] = useState(null);
  const path = `${base}/apps/${app.id}`;
  const mayChange = project.state === "active";

  if (created) {
    return (
      <ShownToken
        created={created}
        project={project}
        onSaved={() => {
          setCreated(null);
          router.refresh();
        }}
      />
    );
  }
  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/apps`}>All apps</BackLink>
      <PageHeader
        title={app.name}
        description={<code className="font-mono text-sm break-all">{app.token_start}</code>}
      />
      <SettingsGroup title="Token" description="A new one stops the old one at once.">
        <Facts
          rows={[
            [
              "Made",
              <span key="made">
                <Day at={app.created_at} />
                {app.created_by && ` by ${app.created_by}`}
              </span>,
            ],
            ["Last used", used(app.last_used_at)],
          ]}
        />
        {mayChange &&
          (asking === "token" ? (
            <Question
              title={`Make a new token for ${app.name}?`}
              text="The program stops working until it has the new one."
              yes="Make new token"
              working="Making..."
              onNo={close}
              onYes={() =>
                act("POST", `${path}/new-token`, {
                  at: `${path}?ask=token`,
                  explain: tooMuch,
                  done: (created) => void setCreated(created),
                })
              }
            />
          ) : (
            <SettingsItem name="New token" text="If you lost it, or if someone else may have it.">
              <Button onClick={(event) => ask("token", event)}>New token</Button>
            </SettingsItem>
          ))}
      </SettingsGroup>
      {mayChange && (
        <>
          <Form
            method="PATCH"
            path={path}
            className="gap-0"
            words={WORDS}
            prepare={withChoices}
            explain={(error) => {
              if (error.code === "step_up_required") window.location.assign(confirmAt(path));
              return tooMuch(error);
            }}
            onDone={(_, { name }) => {
              setNews(`${name} is saved. It counts from the next request.`);
              window.scrollTo(0, 0);
              router.refresh();
            }}
          >
            <AppFields {...{ app, mayHave, project }} />
            <Section>
              <div className="px-edge py-5 md:py-6">
                <SubmitButton working="Saving...">Save app</SubmitButton>
              </div>
            </Section>
          </Form>
          <SettingsGroup title="Remove" description="What the app wrote stays, with its name.">
            {asking === "remove" ? (
              <Question
                title={`Remove ${app.name}?`}
                text="Its token stops working at once. This cannot be undone."
                yes="Remove app"
                working="Removing..."
                onNo={close}
                onYes={() =>
                  act("DELETE", path, {
                    done: () => {
                      leaveNews(`${app.name} is removed.`);
                      router.push(`${base}/apps`);
                    },
                  })
                }
              />
            ) : (
              <SettingsItem name="Remove this app" text="The program can do nothing here any more.">
                <Button variant="danger" onClick={(event) => ask("remove", event)}>
                  Remove app
                </Button>
              </SettingsItem>
            )}
          </SettingsGroup>
        </>
      )}
    </>
  );
}
