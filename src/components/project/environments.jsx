"use client";

import { News, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { RowAction } from "@/components/ui/row-actions";
import { Environment, Status } from "@/components/ui/status";
import { useQuestions } from "@/lib/questions";

const TEXT = {
  production: "What your live website reads.",
  staging: "For checking content before it goes live.",
  development: "For building. A page on http://localhost can read it too.",
};
const COLUMNS = [
  { name: "Environment", width: "w-[44%] @max-3xl:w-auto" },
  { name: "Websites", wide: true },
  { name: "API keys", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const NAMES = { production: "Production", staging: "Staging", development: "Development" };
const ADDRESS = {
  preview_origin: {
    not_verified: [
      "This is no verified website of this environment. Write it with https:// and without a path.",
      "Enter a verified website",
    ],
  },
};

/** The website that shows drafts, for one environment. */
function PreviewWebsite({ base, id, kind, preview_origin, onDone }) {
  return (
    <Form
      method="PATCH"
      path={`${base}/environments/${id}`}
      words={ADDRESS}
      className="max-w-[480px] gap-4"
      onDone={(_, sent) => onDone(NAMES[kind], sent.preview_origin)}
    >
      <FormField
        as={Field}
        label={`Website for ${NAMES[kind].toLowerCase()}, optional`}
        hint={
          kind === "development"
            ? "Such as http://localhost:4000, or a verified website."
            : "A verified website of this environment, such as https://www.example.com."
        }
        name="preview_origin"
        id={`preview-${kind}`}
        defaultValue={preview_origin ?? ""}
      />
      <SubmitButton working="Saving..." variant="secondary" className="self-start">
        Save website
      </SubmitButton>
    </Form>
  );
}

export function Environments({ project, base, environments }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions();
  const mayChange = project.permissions.includes("environments.manage") && project.state === "active";
  const now = async (path, text) => {
    const problem = await act("POST", `${base}/environments${path}`, { done: () => text });
    if (problem) setNews({ tone: "danger", text: problem });
  };

  return (
    <>
      <News news={news} />
      <PageHeader title="Environments" description="Where content is published. A key for one never opens another.">
        {mayChange && !environments.some(({ kind }) => kind === "staging") && (
          <Button variant="primary" onClick={() => now("", "Staging is ready. It is empty and has no keys yet.")}>
            Add staging
          </Button>
        )}
      </PageHeader>
      <Section>
        <DataTable
          label="Environments"
          columns={COLUMNS}
          rows={environments.map(({ id, kind, archived_at, websites, keys }) => ({
            id,
            cells: [
              <div key="name" className="font-medium">
                {archived_at ? <Status tone="archived">Staging, archived</Status> : <Environment kind={kind} />}
                <span className="block text-sm font-normal text-muted">
                  {archived_at ? "Can be read, not changed." : TEXT[kind]}
                </span>
                <NarrowOnly>
                  {websites} {websites === 1 ? "website" : "websites"}, {keys} {keys === 1 ? "key" : "keys"}
                </NarrowOnly>
              </div>,
              websites,
              keys,
              kind !== "staging" ? (
                <span key="always" className="block text-right text-sm whitespace-nowrap text-muted">
                  Always there
                </span>
              ) : (
                mayChange &&
                (archived_at ? (
                  <RowAction
                    key="reopen"
                    aria-label="Reopen staging"
                    onClick={() => now(`/${id}/reopen`, "Staging is open again, with its websites and keys.")}
                  >
                    Reopen
                  </RowAction>
                ) : (
                  <RowAction
                    key="archive"
                    aria-label="Archive staging"
                    aria-expanded={asking === id}
                    onClick={(event) => ask(id, event)}
                  >
                    Archive
                  </RowAction>
                ))
              ),
            ],
            below: asking === id && (
              <Question
                title="Archive staging?"
                text="Its websites and keys stop at once. Its content stays, and you can read it. You can reopen staging at any time."
                yes="Archive staging"
                working="Archiving..."
                onNo={close}
                onYes={() =>
                  act("POST", `${base}/environments/${id}/archive`, {
                    done: () => "Staging is archived. Production and development are unchanged.",
                  })
                }
              />
            ),
          }))}
        />
      </Section>
      {mayChange && (
        <SettingsGroup title="Previews" description="The website that shows drafts inside of the Studio.">
          {environments
            .filter(({ archived_at }) => !archived_at)
            .map((environment) => (
              <PreviewWebsite
                key={environment.id}
                base={base}
                {...environment}
                onDone={(name, website) => {
                  setNews(website ? `Previews for ${name.toLowerCase()} use ${website}.` : `${name} has no previews.`);
                  router.refresh();
                }}
              />
            ))}
        </SettingsGroup>
      )}
    </>
  );
}
