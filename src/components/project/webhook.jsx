"use client";

import { useState } from "react";
import Link from "next/link";

import { ShownSecret, WebhookFields, withEvents, WORDS } from "@/components/project/webhook-form";
import { WebhookState } from "@/components/project/webhooks";
import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Form, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { RowAction } from "@/components/ui/row-actions";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { confirmAt } from "@/lib/confirm";
import { leaveNews } from "@/lib/news";
import { useQuestions } from "@/lib/questions";
import { eventName } from "@/lib/webhooks";

const COLUMNS = [
  { name: "Message", width: "w-[36%] @max-3xl:w-auto" },
  { name: "State", wide: true },
  { name: "Happened", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const TROUBLE = {
  no_address: "The hostname has no address.",
  forbidden: "The address leads into a private network.",
  no_answer: "Nothing answered within 10 seconds, or the certificate is wrong.",
};

function MessageState({ message }) {
  const { state, status, problem, tries } = message;
  const why = problem === "refused" ? `The answer was ${status}.` : TROUBLE[problem];
  if (state === "delivered") return <Status tone="success">Delivered</Status>;
  if (state === "failed") return <Status tone="danger">Failed. {why}</Status>;
  return <Status tone="wait">{tries ? `Try ${tries} failed. ${why} It is tried again.` : "On its way"}</Status>;
}

const pretty = (body) => {
  try {
    return JSON.stringify(JSON.parse(body), null, 2);
  } catch {
    return body;
  }
};

function Messages({ base, messages, more, before, mayAct, act, setNews, router, id }) {
  const [open, setOpen] = useState(null);

  async function again(message) {
    const problem = await act("POST", `${base}/webhook-messages/${message.id}/again`, {
      explain: (error) => error.code === "webhook_off" && error.message,
      done: () => "The message is on its way again.",
    });
    if (problem) setNews({ tone: "danger", text: problem });
  }

  return (
    <Section>
      <div className="flex flex-wrap items-start justify-between gap-4 px-edge pt-5 pb-4 md:pt-6">
        <div>
          <h2 className="text-lg leading-[1.4] font-medium">Messages</h2>
          <p className="text-muted">What was sent in the last 7 days, the newest first.</p>
        </div>
        <Button size="compact" onClick={() => router.refresh()}>
          Load again
        </Button>
      </div>
      {messages.length ? (
        <DataTable
          label="Messages"
          columns={COLUMNS}
          rows={messages.map((message) => {
            const name = eventName(message.event);
            const shown = open === message.id;
            return {
              id: message.id,
              cells: [
                <span key="event">
                  <span className="block font-medium">{name}</span>
                  <NarrowOnly>
                    <span className="block">
                      <MessageState message={message} />
                    </span>
                    <When at={message.created_at} />
                  </NarrowOnly>
                </span>,
                <MessageState key="state" message={message} />,
                <span key="when" className="text-muted">
                  <When at={message.created_at} />
                </span>,
                <RowAction
                  key="show"
                  aria-expanded={shown}
                  aria-label={`${shown ? "Close" : "Show"} ${name}`}
                  onClick={() => setOpen(shown ? null : message.id)}
                >
                  {shown ? "Close" : "Show"}
                </RowAction>,
              ],
              below: shown && (
                <div className="flex flex-col items-start gap-4">
                  <pre
                    role="region"
                    aria-label="Body of the message"
                    className="rounded-md bg-subtle p-3 font-mono text-sm wrap-anywhere whitespace-pre-wrap"
                  >
                    {pretty(message.body)}
                  </pre>
                  {mayAct && message.state !== "waiting" && (
                    <Button size="compact" onClick={() => again(message)}>
                      Send again
                    </Button>
                  )}
                </div>
              ),
            };
          })}
        />
      ) : (
        <p className="px-edge pb-6 text-muted">
          {before ? "There is nothing older than this." : "Nothing was sent yet. Send a test message to try it."}
        </p>
      )}
      {(more || before) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
          {before && (
            <Button asChild>
              <Link href={`${base}/webhooks/${id}`}>Newest</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={`${base}/webhooks/${id}?before=${messages.at(-1).id}`}>Older</Link>
            </Button>
          )}
        </nav>
      )}
    </Section>
  );
}

export function Webhook({ project, base, detail, list, before, first }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions(first);
  const [renewed, setRenewed] = useState(null);
  const { id, name, url, environment, events, off } = detail;
  const path = `${base}/webhooks/${id}`;
  const mayChange = project.state === "active";

  if (renewed) {
    return (
      <ShownSecret
        renewed
        created={renewed}
        onSaved={() => {
          setRenewed(null);
          router.refresh();
        }}
      />
    );
  }

  async function tell(promise) {
    const problem = await promise;
    if (problem) setNews({ tone: "danger", text: problem });
  }
  const turn = (on) =>
    tell(
      act("PATCH", path, {
        body: { name, url, environment, events, on },
        done: () => (on ? `${name} is on. It hears about everything from now on.` : `${name} is off.`),
      }),
    );

  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/webhooks`}>All webhooks</BackLink>
      <PageHeader title={name} description={<WebhookState off={off} />}>
        {mayChange && (
          <div className="flex flex-wrap gap-3">
            {off ? (
              <Button variant="primary" onClick={() => turn(true)}>
                Switch on
              </Button>
            ) : (
              <Button
                onClick={() =>
                  tell(act("POST", `${path}/test`, { done: () => "A test message is on its way. It appears below." }))
                }
              >
                Send test message
              </Button>
            )}
          </div>
        )}
      </PageHeader>
      <Messages {...list} {...{ base, before, act, setNews, router, id }} mayAct={mayChange && !off} />
      {mayChange && (
        <>
          <Form
            method="PATCH"
            path={path}
            className="gap-0"
            words={WORDS}
            prepare={(values) => ({ ...withEvents(values), on: !off })}
            explain={(error) => {
              if (error.code === "step_up_required") window.location.assign(confirmAt(path));
            }}
            onDone={(_, { name }) => {
              setNews(`${name} is saved.`);
              window.scrollTo(0, 0);
              router.refresh();
            }}
          >
            <WebhookFields webhook={detail} environments={project.environments} />
            <Section>
              <div className="px-edge py-5 md:py-6">
                <SubmitButton working="Saving...">Save webhook</SubmitButton>
              </div>
            </Section>
          </Form>
          <SettingsGroup title="Secret, pause and delete" description="The secret signs each message.">
            {asking === "secret" ? (
              <Question
                title="Make a new secret?"
                text="For one day, messages are signed with both, so you have time to change your program."
                yes="Make new secret"
                working="Making..."
                tone="primary"
                onNo={close}
                onYes={() =>
                  act("POST", `${path}/new-secret`, {
                    at: `${path}?ask=secret`,
                    done: (created) => void setRenewed(created),
                  })
                }
              />
            ) : (
              <SettingsItem name="Signing secret" text="Make a new one if you lost it, or if someone else may have it.">
                <Button onClick={(event) => ask("secret", event)}>New secret</Button>
              </SettingsItem>
            )}
            {!off && (
              <SettingsItem name="Pause" text="What happens in the meantime is not sent later.">
                <Button onClick={() => turn(false)}>Switch off</Button>
              </SettingsItem>
            )}
            {asking === "delete" ? (
              <Question
                title={`Delete ${name}?`}
                text="Its messages go with it, also those that still wait. This cannot be undone."
                yes="Delete webhook"
                working="Deleting..."
                onNo={close}
                onYes={() =>
                  act("DELETE", path, {
                    done: () => {
                      leaveNews(`${name} is deleted.`);
                      router.push(`${base}/webhooks`);
                    },
                  })
                }
              />
            ) : (
              <SettingsItem name="Delete this webhook" text="Its address gets no more messages.">
                <Button variant="danger" onClick={(event) => ask("delete", event)}>
                  Delete webhook
                </Button>
              </SettingsItem>
            )}
          </SettingsGroup>
        </>
      )}
    </>
  );
}
