"use client";

import Link from "next/link";

import { EventList } from "@/components/project/events";
import { ToEnvironment } from "@/components/project/other-environments";
import { ProjectState } from "@/components/project/projects";
import { PageHeader, News, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Facts } from "@/components/ui/facts";
import { Note } from "@/components/ui/note";
import { TextLink } from "@/components/ui/text-link";
import { Day, When } from "@/components/ui/when";
import { count } from "@/lib/count";
import { useNews } from "@/lib/news";
import { mayManageKeysOf } from "@/lib/permissions";
import { together } from "@/lib/together";

const To = ({ href, variant, children }) => (
  <Button asChild variant={variant}>
    <Link href={href}>{children}</Link>
  </Button>
);

const none = (text) => <span className="text-muted">{text}</span>;

export function Overview({ project, base, overview }) {
  const [news] = useNews();
  const { environments, websites, keys, people, content, recent } = overview;
  const active = project.state === "active";
  const may = (permission) => project.permissions.includes(permission) && active;

  const facts = [
    websites && [
      "Main website",
      websites.main ? (
        <TextLink key="site" href={`${base}/websites/${websites.main.id}`}>
          {websites.main.host}
        </TextLink>
      ) : (
        none("None yet")
      ),
    ],
    ["State", <ProjectState key="state" state={project.state} />],
    content && [
      "Production",
      content.published_at ? (
        <span key="published">
          Last change <When at={content.published_at} inside />
        </span>
      ) : (
        none("Nothing published yet")
      ),
    ],
    people && ["Members", people.members],
  ].filter(Boolean);

  // Every website reads with a key, also a verified one, so keys alone decide this.
  const unread = active && keys?.total > 0 && !keys.for_production;

  // An archived project needs nothing until it is open again.
  const attention = [
    ...(websites?.missing ?? []).map(({ id, host, ends_at }) => (
      <SettingsItem
        key={id}
        name={`${host} lost its DNS record`}
        text={
          <>
            It loses access on <Day at={ends_at} /> if the record does not come back.
          </>
        }
      >
        <To href={`${base}/websites/${id}`}>See what to fix</To>
      </SettingsItem>
    )),
    ...(keys?.ending ?? []).map(({ id, name, ends_at }) => (
      <SettingsItem
        key={id}
        name={`The key ${name} ends soon`}
        text={
          <>
            Programs that use it stop getting content on <Day at={ends_at} />.
          </>
        }
      >
        <To href={`${base}/keys/${id}`}>Open key</To>
      </SettingsItem>
    )),
    people?.without_two_step > 0 && (
      <SettingsItem
        key="codes"
        name={
          people.without_two_step === 1
            ? "1 member has no two-step codes"
            : `${people.without_two_step} members have no two-step codes`
        }
        text="People whose role lets others in cannot open the project without them."
      >
        <To href={`${base}/members`}>See members</To>
      </SettingsItem>
    ),
  ].filter((item) => item && active);

  const next = [
    websites && !websites.total && may("websites.manage") && (
      <SettingsItem
        key="site"
        name="Add your website"
        text="Its pages can read content once you prove that the name is yours."
      >
        <To href={`${base}/websites/new`}>Add website</To>
      </SettingsItem>
    ),
    websites?.total > 0 && !websites.verified && !websites.missing.length && may("websites.manage") && (
      <SettingsItem
        key="proof"
        name={websites.main ? `Prove that you control ${websites.main.host}` : "Prove that the website is yours"}
        text="Add one DNS record. Until then, its pages cannot read content in the browser."
      >
        <To href={websites.main ? `${base}/websites/${websites.main.id}` : `${base}/websites`}>Show the record</To>
      </SettingsItem>
    ),
    keys && !keys.total && may("keys.manage") && (
      <SettingsItem key="key" name="Create an API key" text="Your website sends it with every request.">
        <To href={`${base}/keys/new`}>Create key</To>
      </SettingsItem>
    ),
    people?.members === 1 && !people.waiting_invitations && may("members.invite") && (
      <SettingsItem key="people" name="Invite people" text="They get an email with a link that works for 7 days.">
        <To href={`${base}/invitations`}>Invite people</To>
      </SettingsItem>
    ),
  ].filter(Boolean);

  const waiting = websites && websites.total - websites.verified - websites.missing.length;
  const parts = websites && [
    websites.verified && `${websites.verified} verified`,
    waiting && `${waiting} not verified`,
    websites.missing.length && `${websites.missing.length} without its record`,
  ];

  const names = together(environments);
  const inWords = names[0].toUpperCase() + names.slice(1);

  return (
    <>
      <News news={news} />
      <PageHeader title={project.name} description={project.description} />
      <Section>
        <h2 className="sr-only">Facts</h2>
        <div className="px-edge py-5 md:py-6">
          <Facts rows={facts} />
        </div>
      </Section>
      {unread && (
        <Section>
          <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-4 px-edge py-5 md:py-6">
            <Note tone="warning" role="status">
              <p className="font-medium">No website can read production yet</p>
              <p className="max-w-[600px] text-muted">
                There are keys, but none for production. A live website needs its own key.
              </p>
            </Note>
            {mayManageKeysOf(project, "production") && (
              <ToEnvironment base={base} kind="production" href={`${base}/keys/new`} variant="primary">
                Create production key
              </ToEnvironment>
            )}
          </div>
        </Section>
      )}
      {attention.length > 0 && (
        <SettingsGroup title="Needs attention" description="Only things that someone in the project can change.">
          {attention}
        </SettingsGroup>
      )}
      {next.length > 0 && (
        <SettingsGroup title="Next steps" description="In any order. Each one disappears once it is done.">
          {next}
        </SettingsGroup>
      )}
      {recent && (
        <SettingsGroup title="Recent activity" description="The last changes to settings and access.">
          <EventList events={recent} />
          <div>
            <To href={`${base}/activity`}>Open activity</To>
          </div>
        </SettingsGroup>
      )}
      <SettingsGroup
        title="Set up"
        description={
          active
            ? "What can read content, in every environment."
            : "Nothing here is used while the project is archived."
        }
      >
        {websites && (
          <SettingsItem
            name={count(websites.total, "website")}
            text={
              websites.total
                ? `${parts.filter(Boolean).join(", ")}.`
                : "A website that loads content on its own server needs only a key."
            }
          >
            <To href={`${base}/websites`}>Open websites</To>
          </SettingsItem>
        )}
        <SettingsItem
          name={count(environments.length, "environment")}
          text={`${inWords}. A key for one never opens another.`}
        >
          {websites && <To href={`${base}/environments`}>Open environments</To>}
        </SettingsItem>
        {keys && (
          <SettingsItem
            name={count(keys.total, "API key")}
            text={
              keys.last_used_at ? (
                <>
                  Last request: <When at={keys.last_used_at} />
                </>
              ) : (
                "No request yet."
              )
            }
          >
            <To href={`${base}/keys`}>Open keys</To>
          </SettingsItem>
        )}
        {people && (
          <SettingsItem
            name={count(people.waiting_invitations, "waiting invitation")}
            text="Whoever accepts one becomes a member."
          >
            <To href={`${base}/members`}>Open members</To>
          </SettingsItem>
        )}
      </SettingsGroup>
    </>
  );
}
