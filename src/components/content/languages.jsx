"use client";

import { News, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { CheckRow } from "@/components/ui/check-row";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { RowAction, RowName } from "@/components/ui/row-actions";
import { languageName } from "@/lib/languages";
import { useQuestions } from "@/lib/questions";

const COLUMNS = [
  { name: "Language", width: "w-[44%] @max-3xl:w-auto" },
  { name: "Entries", wide: true },
  { name: "Role", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];
const WORDS = {
  code: {
    invalid_language: ["This is no language code. It looks like de or pt-BR.", "Enter a language code"],
    taken: ["The project has this language already.", "Enter another language"],
  },
};

export function Languages({ project, base, languages }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions();
  const mayChange = project.permissions.includes("types.manage") && project.state === "active";
  const empty = languages.every(({ entries }) => !entries);
  return (
    <>
      <News news={news} />
      <PageHeader
        title="Languages"
        description="Every entry starts in the main language and can be written in the others."
      />
      <Section>
        <DataTable
          label="Languages"
          columns={COLUMNS}
          rows={languages.map(({ code, main, entries }) => {
            const name = languageName(code);
            return {
              id: code,
              cells: [
                <RowName key="name" name={name} under={code} mono>
                  <NarrowOnly>
                    {main && "Main language, "}
                    {entries} {entries === 1 ? "entry" : "entries"}
                  </NarrowOnly>
                </RowName>,
                entries,
                main ? "Main language" : "",
                mayChange && !main && !entries && (
                  <RowAction
                    key="remove"
                    aria-label={`Remove ${name}`}
                    aria-expanded={asking === code}
                    onClick={(event) => ask(code, event)}
                  >
                    Remove
                  </RowAction>
                ),
              ],
              below: asking === code && (
                <Question
                  title={`Remove ${name}?`}
                  text="Nothing is written in it. You can add it again at any time."
                  yes="Remove language"
                  working="Removing..."
                  onNo={close}
                  onYes={() =>
                    act("DELETE", `${base}/languages/${code}`, {
                      explain: (error) => error.code === "has_entries" && error.message,
                      done: () => `${name} is removed.`,
                    })
                  }
                />
              ),
            };
          })}
        />
      </Section>
      {mayChange && (
        <SettingsGroup title="Add a language" description="A language with written entries cannot be removed.">
          <Form
            key={languages.length}
            path={`${base}/languages`}
            words={WORDS}
            prepare={({ code, main }) => ({ code, main: main === "true" })}
            explain={(error) => ["has_entries", "too_many"].includes(error.code) && error.message}
            onDone={(_, { code }) => {
              setNews(`${languageName(code)} is added.`);
              router.refresh();
            }}
            className="max-w-[480px] gap-5"
          >
            <FormField
              as={Field}
              label="Language code"
              name="code"
              hint="Such as de for German, pt-BR for Portuguese in Brazil or zh-Hant."
              spellCheck={false}
              autoCapitalize="none"
              className="max-w-40 font-mono"
            />
            {empty && (
              <CheckRow
                name="main"
                value="true"
                label="Make it the main language"
                why="It takes the place of the main language now. Possible only while nothing is written."
              />
            )}
            <SubmitButton working="Adding..." className="self-start">
              Add language
            </SubmitButton>
          </Form>
        </SettingsGroup>
      )}
    </>
  );
}
