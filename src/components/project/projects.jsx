"use client";

import Link from "next/link";

import { PageHeader, News, Section } from "@/components/layout/page";
import { State } from "@/components/layout/state";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Question } from "@/components/ui/question";
import { RowAction, RowName } from "@/components/ui/row-actions";
import { RowMenu } from "@/components/ui/row-menu";
import { Environment, Status } from "@/components/ui/status";
import { TextLink } from "@/components/ui/text-link";
import { Filter, SearchField, Toolbar, withFilters } from "@/components/ui/toolbar";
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

export const COLUMNS = [
  { name: "Project", width: "w-[26%] @max-3xl:w-auto" },
  { name: "Main website", wide: true },
  { name: "Environment", wide: true },
  { name: "Members", wide: true },
  { name: "State", wide: true },
  { name: "Last activity", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];
const DELETED = [
  { name: "Project", width: "w-[42%] @max-3xl:w-auto" },
  { name: "Deleted by", wide: true },
  { name: "Erased for good on", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const STATES = [["", "Every state"], ...Object.entries(PROJECT_STATES).map(([state, [, word]]) => [state, word])];
const SORTS = [
  ["", "Last activity first"],
  ["created", "Newest first"],
  ["name", "By name"],
];

const at = (filters) => withFilters("/projects", filters);

/** The pages of a project that the menu of its row leads to, for those who may open them. */
function linksOf({ slug, owner, permissions }) {
  const may = (permission) => permissions.includes(permission);
  return [
    (owner || may("project.settings.update")) && ["Settings", `/projects/${slug}/settings`],
    may("websites.read") && ["Websites", `/projects/${slug}/websites`],
    may("websites.read") && ["Environments", `/projects/${slug}/environments`],
    may("members.read") && ["Members", `/projects/${slug}/members`],
  ].filter(Boolean);
}

function Nothing({ filters }) {
  let text = "No open project.";
  if (filters.after) text = "There are no more projects.";
  else if (filters.search) text = `No project has "${filters.search}" in its name.`;
  else if (filters.state) text = `No project is ${PROJECT_STATES[filters.state][1].toLowerCase()}.`;
  return (
    <p className="flex flex-wrap items-center gap-3 px-edge py-6 text-muted">
      {text}
      {(filters.search || filters.state) && <TextLink href="/projects">Show every project</TextLink>}
    </p>
  );
}

export function lastOwnerText(slug) {
  return (
    <>
      You are the only owner, so you cannot leave. First{" "}
      <TextLink href={`/projects/${slug}/members`}>make someone else an owner</TextLink>.
    </>
  );
}

/** Asked in the list and in the settings. */
export const ArchiveQuestion = ({ name, onYes, onNo }) => (
  <Question
    title={`Archive ${name}?`}
    text="Its API keys stop at once, so websites that use them get no more content. Everyone can still read everything, and nobody can change anything. An owner can reopen it at any time."
    yes="Archive project"
    working="Archiving..."
    tone="primary"
    onNo={onNo}
    onYes={onYes}
  />
);

const Create = () => (
  <Button asChild variant="primary">
    <Link href="/projects/new">Create project</Link>
  </Button>
);

export function Projects({ me, projects, deleted, next, filters, first }) {
  const { asking, news, ask, close, act } = useQuestions(first);
  const banner = <News news={news} />;
  const filtered = Object.values(filters).some(Boolean);

  if (!projects.length && !deleted.length && !filtered) {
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

  const rows = projects.map((project) => {
    const { slug, name, state, role, owner, members, website, environment, last_activity_at } = project;
    const leaving = asking === slug;
    return {
      id: slug,
      cells: [
        <RowName key="name" initial href={`/projects/${slug}`} name={name} under={role}>
          <NarrowOnly>
            {PROJECT_STATES[state][1]}
            {website && `, ${website}`}
          </NarrowOnly>
        </RowName>,
        website ? (
          <span key="website" className="wrap-anywhere">
            {website}
          </span>
        ) : (
          <span key="website" className="text-muted">
            None yet
          </span>
        ),
        <Environment key="environment" kind={environment} />,
        members,
        <ProjectState key="state" state={state} />,
        <When key="active" at={last_activity_at} />,
        <RowMenu
          key="menu"
          label={`More for ${name}`}
          links={state === "suspended" ? [] : linksOf(project)}
          questions={[
            owner && state === "active" && { name: "Archive project", ask: (event) => ask(`archive-${slug}`, event) },
            { name: "Leave project", danger: true, ask: (event) => ask(slug, event) },
          ].filter(Boolean)}
        />,
      ],
      below: leaving ? (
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
      ) : (
        asking === `archive-${slug}` && (
          <ArchiveQuestion
            name={name}
            onNo={close}
            onYes={() =>
              act("POST", `/projects/${slug}/archive`, {
                // After a check, the question opens in the settings, because this list may have moved on.
                at: `/projects/${slug}/settings?ask=archive`,
                done: () => `${name} is archived.`,
              })
            }
          />
        )
      ),
    };
  });

  return (
    <>
      {banner}
      <PageHeader title="Projects" description="Every project you belong to.">
        <Create />
      </PageHeader>
      <Toolbar key={JSON.stringify(filters)} at={at}>
        <Filter label="State" name="state" value={filters.state} options={STATES} />
        <Filter label="Order" name="sort" value={filters.sort} options={SORTS} />
        <SearchField label="Search projects" name="search" defaultValue={filters.search ?? ""} />
      </Toolbar>
      <Section>
        {rows.length ? <DataTable label="Projects" columns={COLUMNS} rows={rows} /> : <Nothing filters={filters} />}
      </Section>
      {(next || filters.after) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
          {filters.after && (
            <Button asChild>
              <Link href={at({ ...filters, after: "" })}>First page</Link>
            </Button>
          )}
          {next && (
            <Button asChild>
              <Link href={at({ ...filters, after: next })}>Next page</Link>
            </Button>
          )}
        </nav>
      )}
      {deleted.length > 0 && (
        <>
          <div className="px-edge pt-8 pb-5">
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
