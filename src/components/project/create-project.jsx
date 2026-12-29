"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";

import { BackLink, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Environment } from "@/components/ui/status";
import { TextLink } from "@/components/ui/text-link";
import { thingName } from "@/lib/problems";
import { leaveNews } from "@/lib/news";

export function CreateProject() {
  const router = useRouter();
  return (
    <>
      <BackLink href="/projects">All projects</BackLink>
      <PageHeader
        title="Create project"
        description="You become its owner. Nobody else can see it until you invite them."
      />
      <Form
        path="/projects"
        className="gap-0"
        words={thingName("project")}
        tooMany="new projects"
        prepare={({ name, website }) => ({ name, website: website.trim() || null })}
        explain={(error) =>
          error.code === "two_step_required" && (
            <>
              An owner needs two-step codes. <TextLink href="/account/security/authenticator">Set them up</TextLink>,
              then create the project.
            </>
          )
        }
        onDone={({ slug, name }) => {
          leaveNews(`${name} is ready, and you are its owner.`);
          router.push(`/projects/${slug}`);
          router.refresh();
          return "leaving";
        }}
      >
        <SettingsGroup title="Name" description="You can change it later.">
          <div className="max-w-[480px]">
            <FormField
              as={Field}
              label="Project name"
              name="name"
              hint="Rushwork makes the page address from the name and adds four random characters. The address stays the same when you rename the project."
              autoFocus
            />
          </div>
        </SettingsGroup>
        <SettingsGroup title="Website" description="Optional. You can add websites at any time.">
          <div className="max-w-[480px]">
            <FormField
              as={Field}
              label="Hostname"
              name="website"
              hint="Only the name, such as www.example.com. Without https:// and without a path."
              inputMode="url"
              spellCheck={false}
              autoCapitalize="none"
            />
          </div>
        </SettingsGroup>
        <SettingsGroup title="Environments" description="Where content is published. Both come with the project.">
          <SettingsItem name={<Environment kind="production" />} text="What your live website reads." />
          <SettingsItem
            name={<Environment kind="development" />}
            text="For building. A page on http://localhost can read it too."
          />
        </SettingsGroup>
        <Section>
          <div className="flex flex-wrap gap-3 px-4 py-5 md:px-8 md:py-6">
            <SubmitButton working="Creating...">Create project</SubmitButton>
            <Button asChild>
              <Link href="/projects">Cancel</Link>
            </Button>
          </div>
        </Section>
      </Form>
    </>
  );
}
