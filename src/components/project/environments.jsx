"use client";

import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowAction, RowLink, RowName } from "@/components/ui/row-actions";
import { Environment, Status } from "@/components/ui/status";
import { count } from "@/lib/count";
import { ENVIRONMENT_TEXT } from "@/lib/environments";
import { useQuestions } from "@/lib/questions";

export const STAGING_IS_BACK = "Staging is open again, with its websites and keys.";

/** `chosen` is the environment that the other lists show. */
export function Environments({ project, base, environments, chosen }) {
  const { news, setNews, act } = useQuestions();
  const mayChange = project.permissions.includes("environments.manage") && project.state === "active";
  // Only for those who may read content.
  const counted = environments.some(({ published }) => published !== undefined);
  const now = async (path, text) => {
    const problem = await act("POST", `${base}/environments${path}`, { done: () => text });
    if (problem) setNews({ tone: "danger", text: problem });
  };

  return (
    <>
      <News news={news} />
      <PageHeader
        title="Environments"
        description="Each one has its own published content and its own keys. A key for one never opens another."
      >
        {mayChange && !environments.some(({ kind }) => kind === "staging") && (
          <Button variant="primary" onClick={() => now("", "Staging is ready. It is empty and has no keys yet.")}>
            Add staging
          </Button>
        )}
      </PageHeader>
      <Section>
        <DataTable
          label="Environments"
          columns={[
            { name: "Environment", width: "w-[44%] @max-3xl:w-auto" },
            ...(counted ? [{ name: "Published", wide: true }] : []),
            { name: "Websites", wide: true },
            { name: "API keys", wide: true },
            { name: "Actions", quiet: true, width: "w-px" },
          ]}
          rows={environments.map(({ id, kind, archived_at, websites, keys, published }) => ({
            id,
            cells: [
              <RowName
                key="name"
                href={`${base}/environments/${id}`}
                name={archived_at ? <Status tone="archived">Staging, archived</Status> : <Environment kind={kind} />}
                under={archived_at ? "Can be read, not changed." : ENVIRONMENT_TEXT[kind]}
              >
                {kind === chosen && <span className="block text-sm text-muted">Your lists show this one</span>}
                <NarrowOnly>
                  {counted && `${published} published, `}
                  {count(websites, "website")}, {count(keys, "key")}
                </NarrowOnly>
              </RowName>,
              ...(counted ? [published] : []),
              websites,
              keys,
              archived_at && mayChange ? (
                <RowAction
                  key="reopen"
                  aria-label="Reopen staging"
                  onClick={() => now(`/${id}/reopen`, STAGING_IS_BACK)}
                >
                  Reopen
                </RowAction>
              ) : (
                <RowLink key="open" href={`${base}/environments/${id}`} label={`Open ${kind}`}>
                  Open
                </RowLink>
              ),
            ],
          }))}
        />
      </Section>
    </>
  );
}
