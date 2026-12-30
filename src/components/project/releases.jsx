import Link from "next/link";

import { PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { mayReleaseAnywhere } from "@/lib/permissions";
import { fromTo, moves, RELEASE_STATES } from "@/lib/releases";

const COLUMNS = [
  { name: "Release", width: "w-[30%] @max-3xl:w-auto" },
  { name: "From and to", wide: true },
  { name: "State", wide: true },
  { name: "Started", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function ReleaseState({ state }) {
  const [tone, words] = RELEASE_STATES[state];
  return <Status tone={tone}>{words}</Status>;
}

export function Releases({ project, base, releases, more, later }) {
  return (
    <>
      <PageHeader
        title="Releases"
        description="Move content types and entries from one environment to another, all together or not at all."
      >
        {mayReleaseAnywhere(project) && (
          <Button asChild variant="primary">
            <Link href={`${base}/releases/new`}>New release</Link>
          </Button>
        )}
      </PageHeader>
      <Section>
        {releases.length ? (
          <DataTable
            label="Releases"
            columns={COLUMNS}
            rows={releases.map((release) => {
              const name = `Release ${release.number}`;
              const href = `${base}/releases/${release.id}`;
              return {
                id: release.id,
                cells: [
                  <RowName key="name" href={href} name={name} under={moves(release)}>
                    <NarrowOnly>
                      {RELEASE_STATES[release.state][1]}. {fromTo(release)}, <When inside at={release.started_at} />
                    </NarrowOnly>
                  </RowName>,
                  fromTo(release),
                  <ReleaseState key="state" state={release.state} />,
                  <When key="when" at={release.started_at} />,
                  <RowLink key="open" href={href} label={`Open ${name}`}>
                    Open
                  </RowLink>,
                ],
              };
            })}
          />
        ) : (
          <p className="max-w-edge-600 px-edge py-6 text-muted">
            {later
              ? "There is nothing older than this."
              : "Nothing was released yet. A new project gets its content types in production with the first release. Until then, content can be published to development only."}
          </p>
        )}
      </Section>
      {releases.length > 0 && (
        <p className="px-edge py-4 text-sm text-muted">Keys, websites, webhooks and apps never move.</p>
      )}
      {(more || later) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
          {later && (
            <Button asChild>
              <Link href={`${base}/releases`}>Newest</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={`${base}/releases?before=${releases.at(-1).number}`}>Older</Link>
            </Button>
          )}
        </nav>
      )}
    </>
  );
}
