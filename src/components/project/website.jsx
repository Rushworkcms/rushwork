"use client";

import { useEffect, useState } from "react";

import { websiteAnswer, websiteStatus } from "@/components/project/websites";
import { BackLink, News, PageHeader, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CopyRow } from "@/components/ui/copy-row";
import { DotLoader } from "@/components/ui/dot-loader";
import { Question } from "@/components/ui/question";
import { Environment, Status } from "@/components/ui/status";
import { Day, When } from "@/components/ui/when";
import { leaveNews } from "@/lib/news";
import { useQuestions } from "@/lib/questions";

const FOUND = {
  nothing: "There is no TXT record with this name yet. DNS changes can take a day.",
  other: "There is a TXT record with this name, but its value is different. Compare it letter by letter.",
  no_answer: "The DNS servers did not answer. This says nothing about your record, and we ask again.",
  disagree: "Some DNS servers already have your record and others do not. The change is still spreading.",
};
const LEADS = {
  waiting: "Pages on this website cannot read content yet. Add one DNS record and leave it there.",
  taken: "Pages on this website cannot read content from this project.",
  ended: "Pages on this website cannot read content.",
};

export function Website({ project, base, website }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions();
  const [asked, setAsked] = useState(null);
  const { id, host, readable, environment, state, record_name, record_value } = website;
  const path = `${base}/websites/${id}`;
  const mayChange = project.permissions.includes("websites.manage") && project.state === "active";
  const [tone, word] = websiteStatus(website);
  const [answerTone, answer] = websiteAnswer(website);

  // The worker looks a moment after it was asked. The page reads again until the time of the last check has changed.
  const checking = asked && website[asked.watch] === asked.before ? asked.watch : null;
  useEffect(() => {
    if (!checking) return;
    const again = setInterval(() => router.refresh(), 2000);
    const enough = setTimeout(() => setAsked(null), 30_000);
    return () => {
      clearInterval(again);
      clearTimeout(enough);
    };
  }, [checking, router]);

  async function check(what, watch) {
    if (checking) return;
    const before = website[watch];
    const problem = await act("POST", `${path}/${what}`, {
      done: () => {
        setAsked({ watch, before });
      },
    });
    if (problem) setNews({ tone: "danger", text: problem });
  }

  const again = (what, watch, primary) =>
    mayChange && (
      <Button
        variant={primary ? "primary" : "secondary"}
        aria-disabled={Boolean(checking)}
        onClick={() => check(what, watch)}
      >
        {checking === watch && <DotLoader />}
        {checking === watch ? "Checking..." : "Check again"}
      </Button>
    );

  // The part before the name that a DNS provider adds by itself.
  const labels = host.split(".");
  const zone = labels.slice(-2).join(".");
  const short = labels.length > 2 && record_name.slice(0, -zone.length - 1);

  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/websites`}>All websites</BackLink>
      <PageHeader
        title={host}
        description={
          <>
            {readable && `Visitors see it as ${readable}. `}
            {state === "verified" ? `Pages on this website read content from ${environment}.` : LEADS[state]}
          </>
        }
      />

      <SettingsGroup title="State" description="Two separate facts. A website that is down is still yours.">
        <SettingsItem
          name={<Status tone={tone}>{word}</Status>}
          text={
            <>
              {state === "waiting" && (
                <>
                  {FOUND[website.found] ?? "Rushwork has not looked yet."} It keeps looking until{" "}
                  <Day at={website.wait_ends_at} />, and we email the owners when the record is there.
                </>
              )}
              {state === "taken" && (
                <>
                  Your DNS record is right, and another project on this server already uses the name. If that project is
                  yours, remove the website there. Otherwise ask the person who runs this server. Rushwork keeps looking
                  until <Day at={website.wait_ends_at} />.
                </>
              )}
              {state === "ended" && (
                <>
                  {website.verified_at
                    ? "The DNS record was gone for 7 days, so the name may have a new owner by now."
                    : "The DNS record did not come within 7 days."}{" "}
                  Get a new record if the name is yours.
                </>
              )}
              {state === "verified" && !website.missing_since && (
                <>
                  Since <Day at={website.verified_at} />. Rushwork looks for the DNS record every day.
                </>
              )}
              {website.missing_since && state === "verified" && (
                <>
                  Not found since <Day at={website.missing_since} />. {FOUND[website.found]} Access ends 7 days after
                  that, unless the record comes back.
                </>
              )}
              {website.checked_at && (
                <span className="mt-1 block text-sm">
                  Last check: <When at={website.checked_at} />
                </span>
              )}
            </>
          }
        >
          {state === "ended"
            ? mayChange && (
                <Button
                  variant="primary"
                  onClick={async () => {
                    const problem = await act("POST", `${path}/new-record`, {
                      done: () => "This is your new record. The old one proves nothing any more.",
                    });
                    if (problem) setNews({ tone: "danger", text: problem });
                  }}
                >
                  Get a new record
                </Button>
              )
            : again("check", "checked_at", state !== "verified" || website.missing_since)}
        </SettingsItem>
        {state === "verified" && (
          <SettingsItem
            name={<Status tone={answerTone}>{answer}</Status>}
            text={
              website.answer_checked_at ? (
                <>
                  Asked once over HTTPS: <When at={website.answer_checked_at} />
                </>
              ) : (
                "Rushwork asks once over HTTPS, a moment after the proof."
              )
            }
          >
            {again("check-connection", "answer_checked_at", false)}
          </SettingsItem>
        )}
      </SettingsGroup>

      {state !== "ended" && (
        <SettingsGroup
          title="DNS record"
          description={
            state === "verified"
              ? "It has to stay where you manage the DNS of the name."
              : "Add it where you manage the DNS of the name."
          }
        >
          <SettingsItem name="Type" text={<code className="font-mono text-sm text-foreground">TXT</code>} />
          {short && (
            <CopyRow name="Short name" text={`For DNS providers that add ${zone} by themselves.`} value={short} />
          )}
          <CopyRow name={short ? "Full name" : "Name"} text={short && "For all others."} value={record_name} />
          <CopyRow
            name="Value"
            text="Public like every DNS record. It works only for this project."
            value={record_value}
          />
        </SettingsGroup>
      )}

      <SettingsGroup title="Access" description="What the browser may do once the name is proven.">
        <SettingsItem
          name="Allowed address"
          text={
            <>
              <code className="font-mono text-sm break-all text-foreground">https://{host}</code>
              <br />
              This one only. Subdomains and http:// are refused.
            </>
          }
        />
        <SettingsItem
          name={<Environment kind={environment} />}
          text="To use another environment, remove the website and add it again."
        />
      </SettingsGroup>

      {mayChange && (
        <SettingsGroup title="Remove" description="Takes effect at once.">
          {asking === "remove" ? (
            <Question
              title={`Remove ${host}?`}
              text="Its pages stop getting content in the browser. Keys that its server uses keep working. To add it again, you need a new DNS record."
              yes="Remove website"
              working="Removing..."
              onNo={close}
              onYes={() =>
                act("DELETE", path, {
                  done: () => {
                    leaveNews(`${host} is removed. You can delete its DNS record: ${record_name}`);
                    router.push(`${base}/websites`);
                  },
                })
              }
            />
          ) : (
            <SettingsItem name="Remove this website" text="Its pages can no longer read content in the browser.">
              <Button variant="danger" onClick={(event) => ask("remove", event)}>
                Remove website
              </Button>
            </SettingsItem>
          )}
        </SettingsGroup>
      )}
    </>
  );
}
