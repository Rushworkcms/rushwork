"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";

import { BackLink, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { PLACES, rememberEnvironment } from "@/lib/environments";
import { thingName } from "@/lib/problems";

const HINTS = {
  production: "For your live website.",
  staging: "For checking content before it goes live.",
  development: "For a preview or test website. http://localhost can read development without being added.",
};

/** `environments` are the open ones. */
export const environmentOptions = (environments, hints = {}) =>
  environments.filter(({ archived_at }) => !archived_at).map(({ kind }) => [kind, PLACES[kind], hints[kind]]);

/** `chosen` is the environment of the lists. */
export function AddWebsite({ base, environments, chosen }) {
  const router = useRouter();
  return (
    <>
      <BackLink href={`${base}/websites`}>All websites</BackLink>
      <PageHeader title="Add a website" description="Next, you prove with one DNS record that the name is yours." />
      <Form
        path={`${base}/websites`}
        className="gap-0"
        words={thingName("website")}
        tooMany="new websites"
        explain={(error) =>
          error.code === "already_added" && {
            name: "host",
            text: "This project already has this website.",
          }
        }
        onDone={({ id, environment }) => {
          rememberEnvironment(base, environment);
          router.push(`${base}/websites/${id}`);
          router.refresh();
          return "leaving";
        }}
      >
        <SettingsGroup
          title="Website"
          description="Every name is added by itself. example.com and www.example.com are two websites."
        >
          <div className="max-w-[480px]">
            <FormField
              as={Field}
              label="Hostname"
              name="host"
              hint="Only the name, such as www.example.com. Without https:// and without a path."
              inputMode="url"
              spellCheck={false}
              autoCapitalize="none"
              autoFocus
            />
          </div>
        </SettingsGroup>
        <SettingsGroup title="Name" description="For your own lists. Visitors never see it.">
          <div className="max-w-[480px]">
            <FormField as={Field} label="Name, optional" name="name" hint="Such as Shop or Preview." />
          </div>
        </SettingsGroup>
        <SettingsGroup
          title="Environment"
          description="Pages on this website can read this one and no other. You can move it later."
        >
          <Choice
            label="Reads content from"
            name="environment"
            options={environmentOptions(environments, HINTS)}
            defaultValue={chosen}
          />
        </SettingsGroup>
        <Section>
          <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
            <SubmitButton working="Adding...">Add website</SubmitButton>
            <Button asChild>
              <Link href={`${base}/websites`}>Cancel</Link>
            </Button>
          </div>
        </Section>
      </Form>
    </>
  );
}
