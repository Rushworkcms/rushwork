"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";

import { BackLink, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";

export const ENVIRONMENT_NAMES = { production: "Production", staging: "Staging", development: "Development" };
const HINTS = {
  production: "For your live website.",
  staging: "For checking content before it goes live.",
  development: "For a preview or test website. http://localhost can read development without being added.",
};

/** `environments` are the open ones. */
export const environmentOptions = (environments, hints = {}) =>
  environments
    .filter(({ archived_at }) => !archived_at)
    .map(({ kind }) => [kind, ENVIRONMENT_NAMES[kind], hints[kind]]);

export function AddWebsite({ base, environments }) {
  const router = useRouter();
  return (
    <>
      <BackLink href={`${base}/websites`}>All websites</BackLink>
      <PageHeader title="Add a website" description="Next, you prove with one DNS record that the name is yours." />
      <Form
        path={`${base}/websites`}
        className="gap-0"
        tooMany="new websites"
        explain={(error) =>
          error.code === "already_added" && {
            name: "host",
            text: "This project already has this website.",
          }
        }
        onDone={({ id }) => {
          router.push(`${base}/websites/${id}`);
          router.refresh();
          return "leaving";
        }}
      >
        <SettingsGroup
          title="Name"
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
        <SettingsGroup title="Environment" description="Pages on this website can read this one and no other.">
          <Choice label="Reads content from" name="environment" options={environmentOptions(environments, HINTS)} />
        </SettingsGroup>
        <Section>
          <div className="flex flex-wrap gap-3 px-4 py-5 md:px-8 md:py-6">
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
