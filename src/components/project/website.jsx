"use client";

import { useEffect, useState } from "react";

import { websiteAnswer, websiteStatus } from "@/components/project/websites";
import { BackLink, News, PageHeader, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { CopyRow } from "@/components/ui/copy-row";
import { DotLoader } from "@/components/ui/dot-loader";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { Environment, Status } from "@/components/ui/status";
import { Day, When } from "@/components/ui/when";
import { PLACES, rememberEnvironment } from "@/lib/environments";
import { leaveNews } from "@/lib/news";
import { mayManageKeysOf } from "@/lib/permissions";
import { thingName } from "@/lib/problems";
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

/** Where a website can go. Production is on one side of a move more often than not, and asks for its own right. */
function targets(project, website) {
  const others = project.environments.filter(({ kind, archived_at }) => !archived_at && kind !== website.environment);
  const allowed = others.filter(
    ({ kind }) => ![kind, website.environment].includes("production") || mayManageKeysOf(project, "production"),
  );
  return [allowed.map(({ kind }) => kind), allowed.length < others.length];
}

function MoveQuestion({ base, website, path, kinds, first, act, onNo }) {
  const [to, setTo] = useState(kinds.includes(first) ? first : kinds[0]);
  const { host, environment } = website;
  return (
    <Question
      title={`Move ${host} to ${to}?`}
      text={`From their next request, its pages get what is published in ${to}. The keys of ${environment} stop working on it, so your website also needs a key for ${to}. The DNS proof stays valid. If you signed in more than 10 minutes ago, we first ask for your password and a code again.`}
      yes={`Move to ${to}`}
      working="Moving..."
      tone="primary"
      onNo={onNo}
      onYes={() =>
        act("PATCH", path, {
          body: { environment: to },
          at: `${path}?ask=move-${to}`,
          done: () => {
            // The lists follow it, or it would be missing from the one beside this page.
            rememberEnvironment(base, to);
            return `${host} reads ${to} now. Its proof is unchanged.`;
          },
        })
      }
    >
      {kinds.length > 1 && (
        <Choice
          label="Move to"
          name="target"
          options={kinds.map((kind) => [kind, PLACES[kind]])}
          defaultValue={to}
          onChange={setTo}
        />
      )}
    </Question>
  );
}

/** What the website is for: its name, whether it is the main one, and which environment it reads. */
function Use({ project, base, website, path, mayChange, questions }) {
  const { asking, setNews, ask, close, act, router } = questions;
  const { host, name, main, environment } = website;
  const [kinds, needsRight] = targets(project, website);
  const move = asking?.startsWith?.("move-") && mayChange && kinds.length > 0;
  return (
    <SettingsGroup title="Use" description="What this website is for.">
      {mayChange ? (
        <div>
          <Form
            method="PATCH"
            path={path}
            words={thingName("website")}
            className="max-w-[480px] gap-4"
            onDone={({ name }) => {
              setNews(name ? `${host} is called ${name} now.` : `${host} has no name now.`);
              router.refresh();
            }}
          >
            <FormField
              as={Field}
              label="Name, optional"
              name="name"
              hint="For your own lists. Visitors never see it."
              defaultValue={name}
            />
            <SubmitButton working="Saving..." variant="secondary" className="self-start">
              Save name
            </SubmitButton>
          </Form>
        </div>
      ) : (
        name && <SettingsItem name={name} text="For your own lists. Visitors never see it." />
      )}
      <SettingsItem
        name="Main website"
        text={
          main
            ? "This one. It is shown in the list of projects and on the overview."
            : "The one that is shown in the list of projects and on the overview."
        }
      >
        {mayChange && (
          <Button
            onClick={async () => {
              const done = () =>
                main ? `${host} is not the main website any more.` : `${host} is the main website now.`;
              const problem = await act("PATCH", path, { body: { main: !main }, done });
              if (problem) setNews({ tone: "danger", text: problem });
            }}
          >
            {main ? "Remove as main website" : "Make it the main website"}
          </Button>
        )}
      </SettingsItem>
      {move ? (
        <MoveQuestion
          key={asking}
          {...{ base, website, path, kinds, act }}
          first={asking.slice("move-".length)}
          onNo={close}
        />
      ) : (
        <SettingsItem
          name={<Environment kind={environment} />}
          text={
            <>
              Its pages read this environment and no other.
              {mayChange &&
                needsRight &&
                " Moving it to production or away from it needs the permission to manage keys of production."}
            </>
          }
        >
          {mayChange && kinds.length > 0 && (
            <Button onClick={(event) => ask(`move-${kinds[0]}`, event)}>Move to another environment</Button>
          )}
        </SettingsItem>
      )}
    </SettingsGroup>
  );
}

export function Website({ project, base, website, first }) {
  const questions = useQuestions(first);
  const { asking, news, setNews, ask, close, act, router } = questions;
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
    const problem = await act("POST", `${path}/${what}`, {
      // This page can be older than the last check, so the time comes from the answer.
      done: (now) => {
        setAsked({ watch, before: now[watch] });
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

      <Use {...{ project, base, website, path, mayChange, questions }} />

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
