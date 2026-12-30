"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CheckCircleIcon, CircleIcon } from "@phosphor-icons/react";

import { BackLink, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { TextArea } from "@/components/ui/text-area";
import { TextLink } from "@/components/ui/text-link";
import { leaveNews } from "@/lib/news";
import { DESCRIPTION, longerThan, thingName } from "@/lib/problems";

const STEPS = ["Project", "Website", "Environments"];
const STEP_OF = { name: 0, description: 0, website: 1, preview_origin: 2 };
const WORDS = {
  ...thingName("project"),
  ...DESCRIPTION,
  preview_origin: {
    not_localhost: [
      "Only an address such as http://localhost:4000 works here. For a website with a name, add the website first.",
      "Enter an address on localhost",
    ],
  },
};
const problem = (name, code) => ({ name, text: WORDS[name][code][0], short: WORDS[name][code][1] });

function Steps({ step }) {
  return (
    <ol aria-label="Steps" className="flex flex-wrap gap-x-5 gap-y-1 px-edge pb-5">
      {STEPS.map((name, index) => (
        <li
          key={name}
          aria-current={index === step ? "step" : undefined}
          className="flex items-center gap-2 text-muted aria-[current=step]:font-medium aria-[current=step]:text-foreground"
        >
          {index < step ? (
            <CheckCircleIcon size={16} className="text-success" aria-hidden="true" />
          ) : (
            <CircleIcon size={16} aria-hidden="true" />
          )}
          {name}
          {index < step && <span className="sr-only">, done</span>}
        </li>
      ))}
    </ol>
  );
}

/** Three steps in one form. A step that is not open keeps its fields, so nothing typed is lost on the way. */
export function CreateProject() {
  const router = useRouter();
  const [step, setStep] = useState(0);
  const [typed, setTyped] = useState({});
  const moved = useRef(false);

  useEffect(() => {
    if (moved.current) document.querySelector(`[data-step="${step}"] input:enabled`)?.focus();
  }, [step]);

  function go(to) {
    moved.current = true;
    setStep(to);
  }

  // The server checks everything again. This only spares the way back from the last step.
  function check({ name, description }) {
    if (step > 0) return;
    if (!name.trim()) return problem("name", "required");
    if (longerThan(80, name)) return problem("name", "too_long");
    if (longerThan(160, description)) return problem("description", "too_long");
  }

  const change = (index, what) => (
    <Button onClick={() => go(index)} aria-label={`Change ${what}`}>
      Change
    </Button>
  );

  return (
    <>
      <BackLink href="/projects">All projects</BackLink>
      <PageHeader
        title="Create project"
        description={`Step ${step + 1} of ${STEPS.length}. Nothing is created until the last step.`}
      />
      <Steps step={step} />
      <Form
        path="/projects"
        className="gap-0"
        words={WORDS}
        tooMany="new projects"
        check={check}
        // Only the last step sends. The others move on, and remember what was typed for their summary.
        request={step < 2 ? (values) => ({ data: { typed: values } }) : undefined}
        prepare={({ name, description, website, staging, preview_origin }) => ({
          name,
          description,
          website: website.trim() || null,
          staging: staging === "yes",
          preview_origin: preview_origin.trim() || null,
        })}
        explain={(error) => {
          const wrong = Object.keys(error.fields ?? {}).map((name) => STEP_OF[name] ?? 0);
          if (wrong.length) go(Math.min(...wrong));
          return (
            error.code === "two_step_required" && (
              <>
                An owner needs two-step codes. <TextLink href="/account/security/authenticator">Set them up</TextLink>,
                then create the project.
              </>
            )
          );
        }}
        onDone={(answer) => {
          if (answer.typed) {
            setTyped(answer.typed);
            return go(step + 1);
          }
          leaveNews(`${answer.name} is ready, and you are its owner.`);
          router.push(`/projects/${answer.slug}`);
          router.refresh();
          return "leaving";
        }}
      >
        <div data-step="0" hidden={step !== 0}>
          <SettingsGroup
            title="Project"
            description="You become its owner. Nobody else can see it until you invite them."
          >
            <div className="flex max-w-[480px] flex-col gap-5">
              <FormField
                as={Field}
                label="Project name"
                name="name"
                hint="Rushwork makes the page address from the name and adds four random characters. The address stays the same when you rename the project."
                autoFocus
              />
              <FormField
                as={TextArea}
                id="description"
                name="description"
                label="Description, optional"
                hint="One or two sentences for the people who work on it. At most 160 characters."
                rows={3}
              />
            </div>
          </SettingsGroup>
        </div>
        {step > 0 && (
          <SettingsGroup title="Project" description="You can change both later.">
            <SettingsItem name={typed.name} text={typed.description || "No description."}>
              {change(0, "name and description")}
            </SettingsItem>
          </SettingsGroup>
        )}
        <div data-step="1" hidden={step !== 1}>
          <SettingsGroup
            title="Website"
            description="Rushwork does not host it. It only needs to know who may read your content."
          >
            <div className="max-w-[480px]">
              <FormField
                as={Field}
                label="Hostname, optional"
                name="website"
                hint="Only the name, such as www.example.com. Without https:// and without a path."
                inputMode="url"
                spellCheck={false}
                autoCapitalize="none"
              />
            </div>
          </SettingsGroup>
        </div>
        {step > 1 && (
          <SettingsGroup title="Website" description="You prove that it is yours after this.">
            <SettingsItem
              name={typed.website || "No website yet"}
              text={
                typed.website ? "Reads production. It becomes the main website." : "You can add websites at any time."
              }
            >
              {change(1, "website")}
            </SettingsItem>
          </SettingsGroup>
        )}
        <div data-step="2" hidden={step !== 2}>
          <SettingsGroup title="Environments" description="Each one has its own published content and its own keys.">
            <div>
              <CheckRow
                label="Production"
                why="What your live website reads. Every project has it."
                defaultChecked
                disabled
              />
              <CheckRow
                label="Development"
                why="For building. A page on http://localhost can read it too. Every project has it."
                defaultChecked
                disabled
              />
              <CheckRow
                name="staging"
                value="yes"
                label="Staging"
                why="For checking content before it goes live. You can add it later."
              />
              <div className="mt-4 max-w-[480px]">
                <FormField
                  as={Field}
                  label="Address for previews, optional"
                  name="preview_origin"
                  hint="The website that shows drafts inside of the Studio, such as http://localhost:4000. Used for development."
                  inputMode="url"
                  spellCheck={false}
                  autoCapitalize="none"
                />
              </div>
            </div>
          </SettingsGroup>
        </div>
        <Section>
          <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
            <SubmitButton working="Creating...">{step < 2 ? "Continue" : "Create project"}</SubmitButton>
            {step === 0 && (
              <Button asChild>
                <Link href="/projects">Cancel</Link>
              </Button>
            )}
            {step > 0 && <Button onClick={() => go(step - 1)}>Back</Button>}
          </div>
        </Section>
      </Form>
    </>
  );
}
