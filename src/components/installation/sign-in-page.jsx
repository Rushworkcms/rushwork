"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";

import { News, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Logo } from "@/components/brand/logo";
import { Weave } from "@/components/brand/weave";
import { Choice } from "@/components/ui/choice";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { TextLink } from "@/components/ui/text-link";
import { thingName } from "@/lib/problems";

const LAYOUTS = [
  ["split", "Split screen", "The name and your sentence at the left, the form at the right."],
  ["centered", "Centered", "One column with the form. The sentence is not shown."],
];
const WORDS = {
  ...thingName("installation", 40),
  sentence: {
    too_long: ["Use at most 120 characters.", "Use a shorter sentence"],
    invalid_name: ["This sentence has characters that cannot be shown. Type it by hand.", "Type the sentence again"],
  },
};

export function SignInPageEditor({ site }) {
  const router = useRouter();
  const [news, setNews] = useState(null);
  const [draft, setDraft] = useState(site);
  const change = (name) => (event) => setDraft({ ...draft, [name]: event.target.value });

  return (
    <>
      <News news={news} />
      <PageHeader
        title="Sign-in page"
        description="What people see before they sign in. This changes the look only, never the security rules."
      />
      <Form
        method="PATCH"
        path="/installation/sign-in-page"
        className="gap-0"
        words={WORDS}
        onDone={() => {
          setNews("Saved. People see it the next time they sign in.");
          window.scrollTo(0, 0);
          router.refresh();
        }}
      >
        <SettingsGroup title="Layout" description="Every page people see while signed out uses it.">
          <Choice
            label="Arrangement"
            name="layout"
            options={LAYOUTS}
            defaultValue={site.layout}
            onChange={(layout) => setDraft({ ...draft, layout })}
          />
        </SettingsGroup>
        <SettingsGroup title="Words" description="Plain text. Links and pictures are not possible.">
          <div className="flex max-w-[480px] flex-col gap-5">
            <FormField as={Field} label="Name" name="name" defaultValue={site.name} onInput={change("name")} />
            <FormField
              as={Field}
              label="Sentence"
              name="sentence"
              defaultValue={site.sentence}
              onInput={change("sentence")}
              hint="At most 120 characters."
            />
          </div>
        </SettingsGroup>
        <SettingsGroup
          title="Preview"
          description={
            <>
              Before you save. The real page is at <span className="font-mono text-sm">/sign-in</span>.
            </>
          }
        >
          <Preview {...draft} />
        </SettingsGroup>
        <Section>
          <div className="px-4 py-5 md:px-8 md:py-6">
            <SubmitButton working="Saving...">Save changes</SubmitButton>
          </div>
        </Section>
      </Form>
      <p className="px-4 pb-5 text-sm text-muted md:px-8">
        Who may create an account is a setting of the server.{" "}
        <TextLink href="/docs/run/configuration">Read about the settings</TextLink>
      </p>
    </>
  );
}

/** The same arrangement in small. It has no real fields, so nobody types a password into it. */
function Preview({ name, sentence, layout }) {
  const brand = (
    <div className="flex items-center gap-2">
      <Logo size={24} />
      <span className="font-semibold wrap-anywhere">{name || "Rushwork"}</span>
    </div>
  );
  const form = (
    <div className="flex w-full max-w-[200px] flex-col gap-2.5">
      <span className="text-md font-semibold">Sign in</span>
      <span className="h-7 rounded-md bg-subtle" />
      <span className="h-7 rounded-md bg-subtle" />
      <span className="grid h-7 place-items-center rounded-md bg-foreground text-xs font-medium text-background">
        Sign in
      </span>
    </div>
  );
  return (
    <div role="img" aria-label={`Preview of the ${layout} sign-in page`} className="max-w-[640px] border">
      {layout === "centered" ? (
        <div className="grid place-items-center py-8">
          <div className="flex flex-col gap-5 border p-6">
            {brand}
            {form}
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-2 max-sm:grid-cols-1">
          <div className="relative flex min-h-[260px] flex-col overflow-hidden border-r p-5 max-sm:min-h-0 max-sm:border-r-0 max-sm:border-b">
            {brand}
            <p className="mt-10 max-w-[15em] text-xl leading-[1.2] font-semibold wrap-anywhere max-sm:mt-3">
              {sentence}
            </p>
            <div className="relative -mx-5 mt-6 -mb-5 flex-1 overflow-hidden text-control max-sm:hidden">
              <Weave stop={5} className="absolute inset-x-0 top-0 h-auto" />
            </div>
          </div>
          <div className="grid place-items-center p-6">{form}</div>
        </div>
      )}
    </div>
  );
}
