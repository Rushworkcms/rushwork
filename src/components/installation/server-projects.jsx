"use client";

import Link from "next/link";

import { PROJECT_STATES, ProjectState } from "@/components/project/projects";
import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Question } from "@/components/ui/question";
import { RowAction, RowLink, RowName } from "@/components/ui/row-actions";
import { useQuestions } from "@/lib/questions";

const COLUMNS = [
  { name: "Project", width: "w-[32%] @max-3xl:w-auto" },
  { name: "Status", wide: true },
  { name: "Owners", wide: true },
  { name: "Members", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function ServerProjects({ projects, next, later, first }) {
  const { asking, news, ask, close, act } = useQuestions(first);
  return (
    <>
      <News news={news} />
      <PageHeader
        title="Projects on this server"
        description="You run this Rushwork server, so you can close any project on it. You see names, owners and size here, and no content."
      />
      <Section>
        {projects.length ? (
          <DataTable
            label="Projects on this server"
            columns={COLUMNS}
            rows={projects.map(({ slug, name, state, owners, members }) => {
              const open = state === "suspended";
              return {
                id: slug,
                cells: [
                  <RowName key="name" initial name={name}>
                    <NarrowOnly>
                      {PROJECT_STATES[state][1]}. {members} {members === 1 ? "member" : "members"}
                    </NarrowOnly>
                  </RowName>,
                  <ProjectState key="state" state={state} />,
                  <span key="owners" className="wrap-anywhere">
                    {owners.join(", ")}
                  </span>,
                  members,
                  <span key="actions" className="flex justify-end gap-2 @max-3xl:flex-col">
                    {!open && (
                      <RowLink
                        className="@max-3xl:w-full"
                        href={`/installation/projects/${slug}/limits`}
                        label={`Limits of ${name}`}
                      >
                        Limits
                      </RowLink>
                    )}
                    <RowAction
                      className="@max-3xl:w-full"
                      variant={open ? "secondary" : "danger"}
                      aria-label={open ? `Open again: ${name}` : `Suspend ${name}`}
                      aria-expanded={asking === slug}
                      onClick={(event) => ask(slug, event)}
                    >
                      {open ? "Open again" : "Suspend"}
                    </RowAction>
                  </span>,
                ],
                below: asking === slug && (
                  <Question
                    title={open ? `Open ${name} again?` : `Suspend ${name}?`}
                    text={
                      open
                        ? "Its members can work in it again, and its API keys work."
                        : "It closes at once for its members, and its API keys stop, so its websites get no content. Nothing is erased, and only you can open it again."
                    }
                    yes={open ? "Open project" : "Suspend project"}
                    working={open ? "Opening..." : "Suspending..."}
                    tone={open ? "primary" : "danger"}
                    onNo={close}
                    onYes={() =>
                      act("POST", `/installation/projects/${slug}/${open ? "open" : "suspend"}`, {
                        at: `/installation/projects?ask=${slug}`,
                        done: () =>
                          open
                            ? `${name} is open again, and its keys work.`
                            : `${name} is suspended. Its owners get an email.`,
                      })
                    }
                  />
                ),
              };
            })}
          />
        ) : (
          <p className="px-edge py-6 text-muted">
            {later ? "There are no more projects." : "Nobody has created a project on this server yet."}
          </p>
        )}
      </Section>
      {(next || later) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
          {later && (
            <Button asChild>
              <Link href="/installation/projects">First page</Link>
            </Button>
          )}
          {next && (
            <Button asChild>
              <Link href={`/installation/projects?after=${encodeURIComponent(next)}`}>Next page</Link>
            </Button>
          )}
        </nav>
      )}
    </>
  );
}
