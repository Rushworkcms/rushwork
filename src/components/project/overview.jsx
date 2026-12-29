"use client";

import Link from "next/link";

import { PageHeader, News, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Day, When } from "@/components/ui/when";
import { useNews } from "@/lib/news";

const To = ({ href, variant, children }) => (
  <Button asChild variant={variant}>
    <Link href={href}>{children}</Link>
  </Button>
);

const count = (number, one, many = `${one}s`) => `${number} ${number === 1 ? one : many}`;

export function Overview({ project, base, overview }) {
  const [news] = useNews();
  const { websites, keys, people } = overview;
  const may = (permission) => project.permissions.includes(permission) && project.state === "active";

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
  ].filter(Boolean);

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
        name="Prove that the website is yours"
        text="Add one DNS record. Until then, its pages cannot read content in the browser."
      >
        <To href={`${base}/websites`}>Show the record</To>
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

  return (
    <>
      <News news={news} />
      <PageHeader
        title={project.name}
        description={
          attention.length || next.length ? "What needs you, and what is set up." : "Nothing needs you right now."
        }
      />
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
      <SettingsGroup title="Set up" description="What can read content, and who works on it.">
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
            name={count(people.members, "member")}
            text={`${count(people.waiting_invitations, "waiting invitation")}.`}
          >
            <To href={`${base}/members`}>Open members</To>
          </SettingsItem>
        )}
        <SettingsItem
          name={count(overview.environments, "environment")}
          text="Where content is published. A key for one never opens another."
        >
          {websites && <To href={`${base}/environments`}>Open environments</To>}
        </SettingsItem>
      </SettingsGroup>
    </>
  );
}
