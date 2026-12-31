"use client";

import { useCallback } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CircleDashedIcon } from "@phosphor-icons/react";

import { jobsOf, TypeJobs } from "@/components/content/builder/jobs";
import { Mark } from "@/components/content/builder/kinds";
import { TypeHeader } from "@/components/content/builder/type-header";
import { BackLink, News, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Question } from "@/components/ui/question";
import { RowName } from "@/components/ui/row-actions";
import { Environment } from "@/components/ui/status";
import { Filter } from "@/components/ui/toolbar";
import { When } from "@/components/ui/when";
import { count } from "@/lib/count";
import { leaveNews } from "@/lib/news";
import { mayPublishTypes } from "@/lib/permissions";
import { useQuestions } from "@/lib/questions";
import { byKey } from "@/lib/shapes";
import { versionWords } from "@/lib/type-changes";
import { aboutField, draftField, draftWords, markOf, sameField, toSend, typePath } from "@/lib/types";

const COLUMNS = [
  { name: "Version", width: "w-[14%] @max-3xl:w-auto" },
  { name: "What changed", width: "w-[34%]", wide: true },
  { name: "Published", wide: true },
  { name: "Used in", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];
const FASTER = "Somebody saved this draft just now. Reload the page and look again.";

export function TypeVersions({ project, base, type, draft, list, work }) {
  const { news, setNews, ask, asking, close, act, router } = useQuestions();
  const at = typePath(base, type);
  const api = `${base}/types/${type.id}`;
  const mayChange = project.permissions.includes("types.manage") && project.state === "active" && !type.archived_at;
  const { versions, more } = list;
  const lost = draft && `Your draft with ${count(draft.changes.length, "change")} is lost.`;

  const over = useCallback(() => router.refresh(), [router]);
  const broken = jobsOf(work.jobs, type).filter(({ state }) => state === "failed");
  const rule = broken.find(({ kind }) => kind === "unique");

  const By = ({ version }) => (
    <>
      <When at={version.published_at} />
      {version.published_by && ` by ${version.published_by}`}
    </>
  );
  const Used = ({ in: places }) =>
    places.length ? (
      <span className="flex flex-col gap-1">
        {places.map((kind) => (
          <Environment key={kind} kind={kind} />
        ))}
      </span>
    ) : (
      <span className="text-muted">Older</span>
    );

  return (
    <>
      <News
        news={
          news ??
          (broken.length > 0 && {
            tone: "danger",
            text: rule
              ? `A rule of version ${rule.version} is not active yet.`
              : `Some work for version ${broken[0].version} did not finish.`,
          })
        }
      />
      <TypeHeader base={base} type={type} current="versions" description="A published version never changes." />
      <TypeJobs {...{ project, base, api, type, act, setNews }} jobs={work.jobs} onOver={over} />
      {draft && (
        <Section>
          <div className="flex flex-col gap-4 px-edge py-4">
            <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
              <p className="flex items-start gap-2">
                <CircleDashedIcon size={16} aria-hidden="true" className="mt-[3px] shrink-0 text-muted" />
                <span>
                  {draftWords(draft.changes.length)}, saved <When at={draft.changed_at} inside />
                  {draft.changed_by && ` by ${draft.changed_by}`}
                </span>
              </p>
              {mayChange && asking !== "discard" && (
                <div className="flex flex-wrap gap-3">
                  <Button size="compact" variant="ghost" onClick={(event) => ask("discard", event)}>
                    Discard draft
                  </Button>
                  <Button asChild size="compact">
                    <Link href={mayPublishTypes(project) ? `${at}/review` : at}>
                      {mayPublishTypes(project) ? "Review changes" : "Open the draft"}
                    </Link>
                  </Button>
                </div>
              )}
            </div>
            {asking === "discard" && (
              <Question
                title="Discard the draft?"
                text={`${lost} ${type.version ? `Version ${type.version} stays as it is.` : "The type has no fields then."} This cannot be undone.`}
                yes="Discard draft"
                working="Discarding..."
                onNo={close}
                onYes={() =>
                  act("DELETE", `${api}/draft?revision=${draft.revision}`, {
                    explain: ({ code }) => code === "changed_meanwhile" && FASTER,
                    done: () => "The draft is discarded.",
                  })
                }
              />
            )}
          </div>
        </Section>
      )}
      <Section>
        {versions.length ? (
          <DataTable
            label="Versions"
            columns={COLUMNS}
            rows={versions.map((version, place) => {
              const { number } = version;
              const words = versionWords(version);
              const older = versions[place + 1]?.number;
              const newest = number === type.version;
              // The newest one is compared with the draft, or else with the one before.
              const pair = newest && draft ? `older=${number}&newer=draft` : older && `older=${older}&newer=${number}`;
              return {
                id: number,
                cells: [
                  <RowName key="name" name={`Version ${number}`}>
                    <NarrowOnly>
                      {words}. <By version={version} />
                    </NarrowOnly>
                    <span className="mt-1 block text-sm @3xl:hidden">
                      <Used in={version.used_in} />
                    </span>
                  </RowName>,
                  words,
                  <By key="by" version={version} />,
                  <Used key="used" in={version.used_in} />,
                  <span key="actions" className="flex justify-end gap-2 @max-3xl:flex-col">
                    {pair && (
                      <Button asChild size="compact">
                        <Link href={`${at}/versions/compare?${pair}`} aria-label={`Compare version ${number}`}>
                          Compare
                        </Link>
                      </Button>
                    )}
                    {mayChange && !newest && (
                      <Button
                        size="compact"
                        aria-label={`Open as draft, version ${number}`}
                        aria-expanded={asking === number}
                        onClick={(event) => ask(number, event)}
                      >
                        Open as draft
                      </Button>
                    )}
                  </span>,
                ],
                below: asking === number && (
                  <Question
                    title={draft ? `Replace the draft with version ${number}?` : `Open version ${number} as a draft?`}
                    text={`${lost ? `${lost} ` : ""}Development keeps version ${type.version} until you publish. Entries keep what was written since.`}
                    yes={draft ? "Replace the draft" : "Open as draft"}
                    working="Opening..."
                    tone={draft ? "danger" : "primary"}
                    onNo={close}
                    onYes={() =>
                      act("POST", `${api}/draft/from/${number}`, {
                        body: { revision: draft?.revision ?? 0 },
                        explain: ({ code }) => code === "changed_meanwhile" && FASTER,
                        done: () => {
                          leaveNews(`The draft is version ${number} now. Fields that came later are retired in it.`);
                          router.push(at);
                        },
                      })
                    }
                  />
                ),
              };
            })}
          />
        ) : (
          <p className="px-edge py-6 text-muted">
            Nothing is published yet. The first version stands here once you publish the draft.
          </p>
        )}
        {more && (
          <p className="border-t px-edge py-3">
            <Button asChild size="compact">
              <Link href={`${at}/versions?before=${versions.at(-1).number}`}>Older versions</Link>
            </Button>
          </p>
        )}
      </Section>
    </>
  );
}

/** Two forms of one type beside each other. `older` and `newer` are `{ name, value, fields }`. */
export function CompareVersions({ base, type, types, kinds, older, newer, offered }) {
  const router = useRouter();
  const at = `${typePath(base, type)}/versions`;
  const [before, now] = [older, newer].map(({ fields }) => fields.map(draftField));
  const names = { kinds: Object.fromEntries(kinds.map((kind) => [kind.kind, kind])), types: byKey(types) };
  const find = (list, field) => list.find(({ id }) => id === field.id);
  const gone = before.filter((field) => !find(now, field) && !field.retired);
  const different = now.filter((field) => {
    const old = find(before, field);
    return old ? !sameField(toSend(field), toSend(old)) : !field.retired;
  });
  const same = now.filter((field) => !field.retired).length - different.filter((field) => !field.retired).length;

  function describe(field, other, fields) {
    if (!field || field.retired) return <span className="text-muted">{field ? "Retired" : "Not there"}</span>;
    const about = aboutField(field, { ...names, fields });
    const alike = other && about === aboutField(other, { ...names, fields });
    const renamed = other && other.key !== field.key;
    return (
      <>
        {renamed && <span className="block font-mono text-sm">{field.key}</span>}
        {!(renamed && alike) && <span className="block">{about}</span>}
        {field.help && other && other.help !== field.help && <span className="block text-muted">{field.help}</span>}
      </>
    );
  }
  const rows = [
    ...different.map((field) => ({ field, old: find(before, field), mark: markOf(field, before) ?? "restored" })),
    ...gone.map((field) => ({ field, old: field, mark: "retired", missing: true })),
  ];
  const go = (event) => {
    const chosen = Object.fromEntries(new FormData(event.currentTarget));
    router.push(`${at}/compare?${new URLSearchParams(chosen)}`);
  };

  return (
    <>
      <BackLink href={at}>All versions</BackLink>
      <PageHeader
        title="Compare"
        description={
          rows.length
            ? `${count(same, "other field is", "other fields are")} the same in both.`
            : "Both have the same fields."
        }
      />
      <form
        key={`${older.value} ${newer.value}`}
        aria-label="What to compare"
        onChange={go}
        className="flex flex-wrap gap-3 px-edge pb-5"
      >
        <Filter
          label="Older"
          name="older"
          value={older.value}
          options={offered.filter(([value]) => value !== "draft")}
        />
        <Filter label="Newer" name="newer" value={newer.value} options={offered} />
      </form>
      <SettingsGroup
        title="Fields"
        description={`In the order of ${newer.value === "draft" ? "the draft" : newer.name.toLowerCase()}.`}
      >
        {rows.map(({ field, old, mark, missing }) => (
          <div key={field.id}>
            <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
              <h3 className="font-medium wrap-anywhere">{field.name}</h3>
              <Mark mark={mark} />
            </div>
            <dl className="mt-2 grid gap-x-6 gap-y-2 @3xl:grid-cols-2">
              <div>
                <dt className="text-sm text-muted">{older.name}</dt>
                <dd className="wrap-anywhere">{describe(old, missing ? undefined : field, before)}</dd>
              </div>
              <div>
                <dt className="text-sm text-muted">{newer.name}</dt>
                <dd className="wrap-anywhere">{describe(missing ? undefined : field, old, now)}</dd>
              </div>
            </dl>
          </div>
        ))}
        {!rows.length && <p className="text-muted">Only the order can be different.</p>}
      </SettingsGroup>
    </>
  );
}
