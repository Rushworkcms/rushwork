"use client";

import { useState } from "react";

import { BackLink, News, PageHeader, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { lastOwnerText } from "@/components/project/projects";
import { Button } from "@/components/ui/button";
import { Question } from "@/components/ui/question";
import { Select } from "@/components/ui/select";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { leaveNews } from "@/lib/news";
import { PERMISSION_GROUPS } from "@/lib/permissions";
import { useQuestions } from "@/lib/questions";

export function Member({ project, base, me, member, permissions, roles }) {
  const { asking, news, ask, close, act, router } = useQuestions();
  const [chosen, setChosen] = useState(member.role_id);
  const { id, name } = member;
  const mine = id === me;
  const may = (permission) => project.permissions.includes(permission) && project.state === "active";
  // The server asks for the same: you give only what you hold yourself.
  const current = roles.find((role) => role.id === member.role_id);
  const given = roles.filter((role) => role.yours_to_give || role.id === member.role_id);
  const mayChange = may("roles.manage") && current?.yours_to_give && given.length > 1;
  const next = roles.find((role) => role.id === chosen);
  const words = PERMISSION_GROUPS.flatMap(({ items }) => items).filter(([key]) => permissions.includes(key));

  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/members`}>All members</BackLink>
      <PageHeader
        title={mine ? `${name} (you)` : name}
        description={
          <>
            {member.email}. Joined: <When at={member.joined_at} />
          </>
        }
      />
      <SettingsGroup title="Role" description="Decides what this person may do here. Other projects are not affected.">
        {asking === "role" && next ? (
          <Question
            title={`Change the role of ${name} to ${next.name}?`}
            text={`${next.owner ? "They can then do everything, also remove you and delete the project." : `${next.description} It counts from their next click.`}${next.needs_two_step && !member.two_step ? " They must turn on two-step codes before they can open the project again." : ""}`}
            yes="Change role"
            working="Changing..."
            tone="primary"
            onNo={() => {
              setChosen(member.role_id);
              close();
            }}
            onYes={() =>
              act("PATCH", `${base}/members/${id}`, {
                body: { role_id: next.id },
                explain: (error) => error.code === "last_owner" && lastOwnerText(project.slug),
                done: () => `${name} now has the role ${next.name}.`,
              })
            }
          />
        ) : mayChange ? (
          <div className="flex max-w-[480px] flex-wrap items-end gap-3">
            <div className="min-w-0 flex-[1_1_220px]">
              <Select
                label={`Role in ${project.name}`}
                name="role_id"
                value={chosen}
                onChange={(event) => setChosen(event.target.value)}
                options={given.map((role) => [role.id, role.name])}
              />
            </div>
            <Button
              variant="primary"
              onClick={(event) => chosen !== member.role_id && ask("role", event)}
              aria-disabled={chosen === member.role_id}
            >
              Save role
            </Button>
          </div>
        ) : (
          <SettingsItem
            name={member.role}
            text={
              may("roles.manage")
                ? "This role holds permissions that you do not have, so you cannot change it."
                : "Your own role does not include changing roles."
            }
          />
        )}
        <SettingsItem
          name={
            <Status tone={member.two_step ? "success" : "warning"}>
              Two-step codes {member.two_step ? "on" : "off"}
            </Status>
          }
          text={
            member.two_step
              ? "Signing in needs a code from their phone."
              : "A stolen password alone opens this account."
          }
        />
      </SettingsGroup>
      <SettingsGroup title="What they may do" description="Everything their role allows in this project.">
        {member.owner ? (
          <p>Everything. Only owners can archive, delete and restore the project.</p>
        ) : (
          <ul className="grid gap-x-8 gap-y-2 sm:grid-cols-2">
            {words.map(([key, text]) => (
              <li key={key}>{text}</li>
            ))}
          </ul>
        )}
      </SettingsGroup>
      {(mine || (may("members.remove") && (current?.yours_to_give ?? false))) && (
        <SettingsGroup
          title={mine ? "Leave" : "Remove"}
          description={
            mine
              ? "You lose access at once."
              : "They lose access at once, on every device. Their account and other projects stay."
          }
        >
          {asking === "remove" ? (
            <Question
              title={mine ? `Leave ${project.name}?` : `Remove ${name} from ${project.name}?`}
              text={mine ? "To come back, you need a new invitation." : "You can invite them again later."}
              yes={mine ? "Leave project" : "Remove from project"}
              working={mine ? "Leaving..." : "Removing..."}
              onNo={close}
              onYes={() =>
                act("DELETE", `${base}/members/${id}`, {
                  explain: (error) => error.code === "last_owner" && lastOwnerText(project.slug),
                  done: () => {
                    leaveNews(mine ? `You left ${project.name}.` : `${name} was removed from ${project.name}.`);
                    router.push(mine ? "/projects" : `${base}/members`);
                  },
                })
              }
            />
          ) : (
            <div>
              <Button variant="danger" aria-expanded={false} onClick={(event) => ask("remove", event)}>
                {mine ? "Leave project" : "Remove from project"}
              </Button>
            </div>
          )}
        </SettingsGroup>
      )}
    </>
  );
}
