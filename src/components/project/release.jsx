"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { entryTitle } from "@/components/content/reference";
import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { ReleaseState } from "@/components/project/releases";
import { Button } from "@/components/ui/button";
import { Facts } from "@/components/ui/facts";
import { Environment, Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { languageName } from "@/lib/languages";
import { mayRelease } from "@/lib/permissions";
import { inShort, isOver, moves, namesOf, place, problemWords } from "@/lib/releases";

function Progress({ release: { state, done, entries } }) {
  const all = done >= entries;
  const words = state === "waiting" ? "Waiting to start" : all ? "Moving everything" : "Checking the entries";
  return (
    <Section>
      <div className="flex max-w-edge-600 flex-col gap-2 px-edge py-5 md:py-6">
        <div role="status" className="flex items-center justify-between gap-4 font-medium">
          <Status tone="wait">{words}</Status>
        </div>
        {entries > 0 && (
          <div className="flex items-center gap-4">
            <div
              role="progressbar"
              aria-label="Checked entries"
              aria-valuemin={0}
              aria-valuemax={entries}
              aria-valuenow={done}
              className="h-1 flex-1 bg-selected"
            >
              {/* An attribute, because the page allows no inline styles. */}
              <svg aria-hidden="true" className="block h-full w-full fill-foreground">
                <rect width={`${(done / entries) * 100}%`} height="100%" />
              </svg>
            </div>
            <span className="shrink-0 text-sm text-muted">
              {done} of {entries}
            </span>
          </div>
        )}
        <p className="text-muted">Websites still get the old content. Everything changes in one moment at the end.</p>
      </div>
    </Section>
  );
}

const OpenEntry = ({ base, entry, title, language }) => (
  <Button asChild>
    <Link href={`${base}/content/${entry}?language=${language}`} aria-label={`Open entry ${title}`}>
      Open entry
    </Link>
  </Button>
);

function Failed({ base, release, names }) {
  return (
    <SettingsGroup title="What happened" description="The release stopped before its last step.">
      {release.problems.map((problem, index) => {
        const title = entryTitle(problem);
        const withdrawn = problem.problem === "review_needed";
        const [short, full] = problemWords(problem, release, names);
        return (
          <SettingsItem
            key={index}
            name={
              <Status tone="danger">
                {withdrawn
                  ? `The approval of ${title} was withdrawn`
                  : `${problem.entry ? title : problem.type ? names.type(problem.type) : "This release"}: ${short[0].toLowerCase()}${short.slice(1)}`}
              </Status>
            }
            text={
              withdrawn
                ? "It was there when the release was checked, and gone when it ran. So nothing of the release was moved."
                : full
            }
          >
            {problem.entry && problem.problem !== "entry_deleted" && (
              <OpenEntry base={base} entry={problem.entry} title={title} language={problem.language} />
            )}
          </SettingsItem>
        );
      })}
    </SettingsGroup>
  );
}

const About = ({ release }) => (
  <SettingsGroup title="Release" description="Its number stays the same, also if it is sent twice.">
    <Facts
      rows={[
        ...(isOver(release) ? [["State", <ReleaseState key="state" state={release.state} />]] : []),
        ["From", <Environment key="from" kind={release.from} />],
        ["To", <Environment key="to" kind={release.to} />],
        [
          "Started",
          <span key="started">
            <When at={release.started_at} />
            {release.started_by && ` by ${release.started_by}`}
          </span>,
        ],
        ...(release.finished_at
          ? [[release.state === "failed" ? "Stopped" : "Finished", <When key="end" at={release.finished_at} />]]
          : [["Moves", moves(release)]]),
      ]}
    />
  </SettingsGroup>
);

export function Release({ project, base, release, types }) {
  const router = useRouter();
  const over = isOver(release);
  const [watched] = useState(!over);
  const name = `Release ${release.number}`;
  const may = mayRelease(project, release.to);

  useEffect(() => {
    if (over) return;
    const timer = setInterval(() => router.refresh(), 2000);
    return () => clearInterval(timer);
  }, [over, router]);

  return (
    <>
      <News
        news={
          watched && over
            ? release.state === "finished"
              ? `${name} is finished. Websites get the new content with their next request.`
              : { tone: "danger", text: `${name} did not run. Nothing was changed.` }
            : null
        }
      />
      <BackLink href={`${base}/releases`}>All releases</BackLink>
      <PageHeader
        title={name}
        description={
          !over
            ? "You can leave this page. The release goes on without you."
            : release.state === "finished"
              ? `${moves(release)} moved to ${place(release.to)}.`
              : `Nothing was changed in ${place(release.to)}.`
        }
      >
        {release.state === "failed" && (may.entries || may.types) && (
          <Button asChild variant="primary">
            <Link href={`${base}/releases/new?from=${release.from}&to=${release.to}&again=${release.id}`}>
              Start again with the same choice
            </Link>
          </Button>
        )}
      </PageHeader>
      {!over && <Progress release={release} />}
      {release.state === "failed" && (
        <Failed base={base} release={release} names={namesOf(types, release.moved_entries)} />
      )}
      <About release={release} />
      {(release.moved_types.length > 0 || release.moved_entries.length > 0) && (
        <SettingsGroup
          title={release.state === "finished" ? "Moved" : "Chosen"}
          description="In exactly these versions."
        >
          {release.moved_types.map((of) => (
            <SettingsItem
              key={of.id}
              name={of.name}
              text={`${of.kind === "component" ? "Component" : "Content type"}. ${of.state === "new" ? "New, " : ""}${inShort(of)}.`}
            />
          ))}
          {release.moved_entries.map(({ id, language, number, ...entry }) => {
            const title = entryTitle(entry);
            return (
              <SettingsItem
                key={`${id} ${language}`}
                name={title}
                text={`Version ${number}, ${languageName(language)}`}
              >
                <OpenEntry base={base} entry={id} title={title} language={language} />
              </SettingsItem>
            );
          })}
        </SettingsGroup>
      )}
    </>
  );
}
