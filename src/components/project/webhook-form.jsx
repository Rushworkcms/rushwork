"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { environmentOptions } from "@/components/project/add-website";
import { ShownOnce } from "@/components/project/shown-once";
import { BackLink, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckGroup, checkedValues } from "@/components/ui/check-group";
import { Choice } from "@/components/ui/choice";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { confirmAt } from "@/lib/confirm";
import { rememberEnvironment } from "@/lib/environments";
import { thingName } from "@/lib/problems";
import { EVENTS, WEBHOOK_WORDS } from "@/lib/webhooks";

const HINTS = {
  production: "For your live website.",
  staging: "It also hears about production, because staging shows the same until something else is published there.",
  development:
    "It also hears about production, because development shows the same until something else is published there.",
};

/** `webhook` is empty for a new one, and then `chosen` is the environment to begin with. */
export function WebhookFields({ webhook, environments, chosen }) {
  return (
    <>
      <SettingsGroup
        title="Address"
        description="Where the messages go. Your program answers with a status from 200 to 299 within 10 seconds."
      >
        <div className="flex max-w-[480px] flex-col gap-5">
          <FormField
            as={Field}
            label="Webhook name"
            name="name"
            hint="Such as what your program does with it."
            defaultValue={webhook?.name}
            autoFocus={!webhook}
          />
          <FormField
            as={Field}
            label="Address"
            name="url"
            hint="Such as https://www.example.com/api/rushwork."
            defaultValue={webhook?.url}
            inputMode="url"
            spellCheck={false}
            autoCapitalize="none"
          />
        </div>
      </SettingsGroup>
      <SettingsGroup
        title="Events"
        description="What it hears about. Messages say which entry changed, never what is written in it."
      >
        <CheckGroup
          label="Events"
          name="events"
          chosen={webhook?.events ?? ["entry.published", "entry.unpublished"]}
          options={EVENTS.map(([value, label, why]) => ({ value, label, why, detail: value }))}
        />
        <Choice
          label="Published where"
          name="environment"
          options={environmentOptions(environments, HINTS)}
          defaultValue={webhook?.environment ?? chosen}
        />
      </SettingsGroup>
    </>
  );
}

export const withEvents = (values) => ({ ...values, events: checkedValues("events") });
export const WORDS = { ...thingName("webhook"), ...WEBHOOK_WORDS };

export function ShownSecret({ created: { webhook, secret }, renewed, onSaved }) {
  return (
    <ShownOnce
      title="Copy your signing secret now"
      description="Rushwork does not show it again. If you lose it, make a new one."
      groups={[
        {
          title: webhook.name,
          description: renewed
            ? "For one day, messages are signed with the old secret too."
            : "For the program at this address.",
          rows: [
            {
              name: "Secret",
              text: "Your program checks with it that a message really comes from here. Keep it in the settings of your server.",
              value: secret,
            },
          ],
        },
      ]}
      saved="I saved the secret"
      onSaved={onSaved}
    />
  );
}

export function NewWebhook({ base, environments, chosen }) {
  const router = useRouter();
  const [created, setCreated] = useState(null);
  if (created) {
    return (
      <ShownSecret
        created={created}
        onSaved={() => {
          router.push(`${base}/webhooks/${created.webhook.id}`);
          router.refresh();
        }}
      />
    );
  }
  return (
    <>
      <BackLink href={`${base}/webhooks`}>All webhooks</BackLink>
      <PageHeader title="Add a webhook" description="The next page shows its signing secret once." />
      <Form
        path={`${base}/webhooks`}
        className="gap-0"
        words={WORDS}
        tooMany="new webhooks"
        prepare={withEvents}
        explain={(error) => {
          if (error.code === "step_up_required") window.location.assign(confirmAt(`${base}/webhooks/new`));
        }}
        onDone={(created) => {
          setCreated(created);
          rememberEnvironment(base, created.webhook.environment);
          window.scrollTo(0, 0);
        }}
      >
        <WebhookFields environments={environments} chosen={chosen} />
        <Section>
          <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
            <SubmitButton working="Adding...">Add webhook</SubmitButton>
            <Button asChild>
              <Link href={`${base}/webhooks`}>Cancel</Link>
            </Button>
          </div>
        </Section>
      </Form>
    </>
  );
}
