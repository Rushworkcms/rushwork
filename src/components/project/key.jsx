"use client";

import { useRef, useState } from "react";

import { ShownKey } from "@/components/project/new-key";
import { BackLink, News, PageHeader, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { Facts } from "@/components/ui/facts";
import { Question } from "@/components/ui/question";
import { Environment } from "@/components/ui/status";
import { Day, When } from "@/components/ui/when";
import { leaveNews } from "@/lib/news";
import { useQuestions } from "@/lib/questions";

const OLD = [
  ["1_hour", "1 hour"],
  ["1_day", "1 day"],
  ["7_days", "7 days"],
];

export function Key({ project, base, detail, first }) {
  const { asking, news, ask, close, act, router } = useQuestions(first);
  const [created, setCreated] = useState(null);
  const old = useRef("1_day");
  const { id, name, kind, shown, environment, drafts, created_by, created_at, last_used_at, ends_at } = detail;
  const path = `${base}/keys/${id}`;
  const mayChange = project.permissions.includes("keys.manage") && project.state === "active";
  const toList = () => {
    router.push(`${base}/keys`);
    router.refresh();
  };

  if (created) return <ShownKey created={created} onSaved={toList} />;
  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/keys`}>All API keys</BackLink>
      <PageHeader title={name} description={<code className="font-mono text-sm break-all">{shown}</code>} />
      <SettingsGroup title="Key" description="None of this can be changed. Create another key for something else.">
        <Facts
          rows={[
            ["Kind", kind === "secret" ? "Secret" : "Public"],
            ["Environment", <Environment key="environment" kind={environment} />],
            ["May", drafts ? "Read published content and drafts" : "Read published content"],
            [
              "Created",
              <span key="created">
                <Day at={created_at} />
                {created_by && ` by ${created_by}`}
              </span>,
            ],
            ["Last used", last_used_at ? <When key="used" at={last_used_at} /> : "Never"],
            ["Ends", ends_at ? <Day key="ends" at={ends_at} /> : "No end date"],
          ]}
        />
      </SettingsGroup>
      {mayChange && (
        <SettingsGroup
          title="Replace or revoke"
          description="Replace it regularly. Revoke it if someone else may have it."
        >
          {asking === "replace" ? (
            <Question
              title={`Replace ${name}?`}
              text="The new key has the same kind and reach. If someone else may have the old key, choose Revoke instead."
              yes="Create new key"
              working="Creating..."
              tone="primary"
              onNo={close}
              onYes={() =>
                act("POST", `${path}/replace`, {
                  body: { old_key_works: old.current },
                  at: `${path}?ask=replace`,
                  done: (key) => void setCreated(key),
                })
              }
            >
              <Choice
                label="The old key works for"
                name="old"
                options={OLD}
                defaultValue="1_day"
                onChange={(value) => (old.current = value)}
              />
            </Question>
          ) : (
            <SettingsItem
              name="Replace this key"
              text="You get a new key, and the old one keeps working while you change your website."
            >
              <Button onClick={(event) => ask("replace", event)}>Replace key</Button>
            </SettingsItem>
          )}
          {asking === "revoke" ? (
            <Question
              title={`Revoke ${name}?`}
              text={
                <>
                  Programs that use it stop getting content at once. This cannot be undone.
                  {last_used_at && (
                    <>
                      {" "}
                      Last used: <When at={last_used_at} />
                    </>
                  )}
                </>
              }
              yes="Revoke key"
              working="Revoking..."
              onNo={close}
              onYes={() =>
                act("POST", `${path}/revoke`, {
                  done: () => {
                    leaveNews(`${name} is revoked. It no longer works anywhere.`);
                    toList();
                  },
                })
              }
            />
          ) : (
            <SettingsItem name="Revoke this key" text="It stops at once and cannot be used again.">
              <Button variant="danger" onClick={(event) => ask("revoke", event)}>
                Revoke key
              </Button>
            </SettingsItem>
          )}
        </SettingsGroup>
      )}
    </>
  );
}
