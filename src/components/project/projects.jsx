"use client";

import Link from "next/link";

import { PageHeader, News, Section } from "@/components/layout/page";
import { State } from "@/components/layout/state";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Question } from "@/components/ui/question";
import { RowAction, RowName } from "@/components/ui/row-actions";
import { Status } from "@/components/ui/status";
import { TextLink } from "@/components/ui/text-link";
import { Day, When } from "@/components/ui/when";
import { useQuestions } from "@/lib/questions";

export const PROJECT_STATES = {
  active: ["success", "Active"],
  archived: ["archived", "Archived"],
  suspended: ["suspended", "Suspended"],
};

export function ProjectState({ state }) {
  const [tone, word] = PROJECT_STATES[state];
  return <Status tone={tone}>{word}</Status>;
}

const COLUMNS = [
  { name: "Project", width: "w-[34%] @max-3xl:w-auto" },
  { name: "Status", wide: true },
  { name: "Your role", wide: true },
  { name: "Members", wide: true },
  { name: "Joined", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];
const DELETED = [
  { name: "Project", width: "w-[42%] @max-3xl:w-auto" },
  { name: "Deleted by", wide: true },
  { name: "Erased for good on", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const people = (count) => `${count} ${count === 1 ? "member" : "members"}`;

export function lastOwnerText(slug) {
  return (
    <>
      You are the only owner, so you cannot leave. First{" "}
      <TextLink href={`/projects/${slug}/members`}>make someone else an owner</TextLink>.
    </>
  );
}

const Create = () => (
  <Button asChild variant="primary">
    <Link href="/projects/new">Create project</Link>
  </Button>
);

export function Projects({ me, projects, deleted, more, later, first }) {
  const { asking, news, ask, close, act } = useQuestions(first);
  const banner = <News news={news} />;

  if (!projects.length && !deleted.length && !later) {
    return (
      <>
        {banner}
        <State
          title="No projects yet"
          text="A project holds content and the people who work on it. Create one, or ask someone to invite you."
        >
          <Create />
        </State>
      </>
    );
  }

  const rows = projects.map(({ slug, name, state, role, owner, members, joined_at }) => ({
    id: slug,
    cells: [
      <RowName key="name" initial href={`/projects/${slug}`} name={name}>
        <NarrowOnly>
          {PROJECT_STATES[state][1]}. {role}, {people(members)}
        </NarrowOnly>
      </RowName>,
      <ProjectState key="state" state={state} />,
      role,
      members,
      <When key="joined" at={joined_at} />,
      <RowAction
        key="leave"
        variant="danger"
        aria-label={`Leave ${name}`}
        aria-expanded={asking === slug}
        onClick={(event) => ask(slug, event)}
      >
        Leave
      </RowAction>,
    ],
    below: asking === slug && (
      <Question
        title={`Leave ${name}?`}
        text={`${owner ? "You are an owner. The other owners keep the project running. " : ""}You lose access at once. To come back, you need a new invitation.`}
        yes="Leave project"
        working="Leaving..."
        onNo={close}
        onYes={() =>
          act("DELETE", `/projects/${slug}/members/${me}`, {
            done: () => `You left ${name}.`,
            explain: (error) => error.code === "last_owner" && lastOwnerText(slug),
          })
        }
      />
    ),
  }));

  return (
    <>
      {banner}
      <PageHeader title="Projects" description="Every project you belong to.">
        <Create />
      </PageHeader>
      <Section>
        {rows.length ? (
          <DataTable label="Projects" columns={COLUMNS} rows={rows} />
        ) : (
          <p className="px-4 py-6 text-muted md:px-8">{later ? "There are no more projects." : "No open project."}</p>
        )}
      </Section>
      {(more || later) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-4 py-5 md:px-8">
          {later && (
            <Button asChild>
              <Link href="/projects">First page</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={`/projects?after=${projects.at(-1).slug}`}>Next page</Link>
            </Button>
          )}
        </nav>
      )}
      {deleted.length > 0 && (
        <>
          <div className="px-4 pt-8 pb-5 md:px-8">
            <h2 className="text-lg font-medium">Deleted projects</h2>
            <p className="text-muted">Only their owners see this list.</p>
          </div>
          <Section>
            <DataTable
              label="Deleted projects"
              columns={DELETED}
              rows={deleted.map(({ slug, name, deleted_by, erase_at }) => ({
                id: slug,
                cells: [
                  <RowName key="name" initial name={name}>
                    <NarrowOnly>
                      Erased on <Day at={erase_at} />
                    </NarrowOnly>
                  </RowName>,
                  deleted_by ?? "Someone who left",
                  <Day key="erased" at={erase_at} />,
                  <RowAction
                    key="restore"
                    aria-label={`Restore ${name}`}
                    aria-expanded={asking === `restore-${slug}`}
                    onClick={(event) => ask(`restore-${slug}`, event)}
                  >
                    Restore
                  </RowAction>,
                ],
                below: asking === `restore-${slug}` && (
                  <Question
                    title={`Restore ${name}?`}
                    text="It opens again for its members, and its websites and keys work again. Its waiting invitations do not come back."
                    yes="Restore project"
                    working="Restoring..."
                    tone="primary"
                    onNo={close}
                    onYes={() =>
                      act("POST", `/projects/${slug}/restore`, {
                        at: `/projects?ask=restore-${slug}`,
                        done: () => `${name} is back, with its members, websites and keys.`,
                      })
                    }
                  />
                ),
              }))}
            />
          </Section>
        </>
      )}
    </>
  );
}
