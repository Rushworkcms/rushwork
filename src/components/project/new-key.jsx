"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { environmentOptions } from "@/components/project/add-website";
import { KeyLimitFields } from "@/components/project/key-limits";
import { ShownOnce } from "@/components/project/shown-once";
import { BackLink, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Choice } from "@/components/ui/choice";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Day } from "@/components/ui/when";
import { confirmAt } from "@/lib/confirm";
import { rememberEnvironment } from "@/lib/environments";
import { LIMIT_WORDS, limitsOf, wrongLimit } from "@/lib/key-limits";
import { mayManageKeysOf } from "@/lib/permissions";
import { thingName } from "@/lib/problems";

const KINDS = [
  ["secret", "Secret", "For a program on your server. It is refused when it comes from a browser."],
  [
    "public",
    "Public",
    "For code in the browser. Everyone can see it there, so it can only read published content, and only your verified websites can use it in a browser.",
  ],
];
const LIFETIMES = [
  ["90_days", "90 days"],
  ["180_days", "180 days"],
  ["1_year", "1 year"],
  ["no_end", "No end", "Nobody is reminded to replace this key. Choose this only if you replace it yourself."],
];

export function ShownKey({ created, onSaved }) {
  const { name, kind, environment, ends_at, key } = created;
  return (
    <ShownOnce
      title="Copy your key now"
      description="Rushwork keeps only a fingerprint of it, so nobody can show it again. If you lose it, replace it."
      groups={[
        {
          title: name,
          description: (
            <>
              {kind === "secret" ? "Secret" : "Public"}, {environment},{" "}
              {ends_at ? (
                <>
                  until <Day at={ends_at} />
                </>
              ) : (
                "no end date"
              )}
              .
            </>
          ),
          rows: [
            {
              name: "Key",
              text:
                kind === "secret"
                  ? "Keep it in the settings of your server or in a password manager. Never put it in code that you share."
                  : "It may stand in the code of your website.",
              value: key,
            },
          ],
        },
        {
          title: "Try it",
          description: "With the key in RUSHWORK_KEY.",
          rows: [
            {
              name: "Command",
              text: "It answers with the names of the project and the environment.",
              value: `curl ${window.location.origin}/delivery/v1/key --header "Authorization: Bearer $RUSHWORK_KEY"`,
            },
          ],
        },
      ]}
      saved="I saved the key"
      onSaved={onSaved}
    />
  );
}

/** `chosen` is the environment of the lists, and `most` the requests a minute that the project may get. */
export function NewKey({ project, base, chosen, most }) {
  const router = useRouter();
  const open = environmentOptions(project.environments);
  const options = open.filter(([environment]) => mayManageKeysOf(project, environment));
  const [created, setCreated] = useState(null);
  const [kind, setKind] = useState("secret");

  if (created) {
    return (
      <ShownKey
        created={created}
        onSaved={() => {
          router.push(`${base}/keys`);
          router.refresh();
        }}
      />
    );
  }
  return (
    <>
      <BackLink href={`${base}/keys`}>All API keys</BackLink>
      <PageHeader title="Create an API key" description="Rushwork shows the key once, on the next page." />
      <Form
        path={`${base}/keys`}
        className="gap-0"
        words={{ ...thingName("key"), ...LIMIT_WORDS }}
        check={wrongLimit(most)}
        tooMany="new keys"
        prepare={({ drafts, ...values }) => ({
          ...values,
          ...limitsOf(values),
          drafts: values.kind === "secret" && drafts === "yes",
        })}
        explain={(error) => {
          if (error.code === "step_up_required") window.location.assign(confirmAt(`${base}/keys/new`));
        }}
        onDone={(key) => {
          setCreated(key);
          // So the list shows the new key.
          rememberEnvironment(base, key.environment);
          window.scrollTo(0, 0);
        }}
      >
        <SettingsGroup title="Name" description="So you know later what it is for.">
          <div className="max-w-[480px]">
            <FormField
              as={Field}
              label="Key name"
              name="name"
              hint="Such as the website or program that uses it."
              autoFocus
            />
          </div>
        </SettingsGroup>
        <SettingsGroup title="Kind" description="Where the key is used.">
          <Choice label="Kind of key" name="kind" options={KINDS} onChange={setKind} />
        </SettingsGroup>
        <SettingsGroup title="Reach" description="A key works in one environment and never changes anything.">
          <Choice label="Environment" name="environment" options={options} defaultValue={chosen} />
          {options.length < open.length && (
            <p className="text-sm text-muted">Your role does not include keys of production.</p>
          )}
          {kind === "secret" && (
            <CheckRow
              name="drafts"
              value="yes"
              label="Read drafts too"
              why="For a preview on your own server. Without it, the key reads published content only."
            />
          )}
        </SettingsGroup>
        <SettingsGroup title="Limits" description="What a stolen key could still do.">
          <KeyLimitFields kind={kind} most={most} />
        </SettingsGroup>
        <SettingsGroup
          title="End date"
          description="A forgotten key stops by itself. We remind the owners 14 days before."
        >
          <Choice label="The key works for" name="lifetime" options={LIFETIMES} defaultValue="180_days" />
        </SettingsGroup>
        <Section>
          <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
            <SubmitButton working="Creating...">Create key</SubmitButton>
            <Button asChild>
              <Link href={`${base}/keys`}>Cancel</Link>
            </Button>
          </div>
        </Section>
      </Form>
    </>
  );
}
