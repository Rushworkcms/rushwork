"use client";

import { useRef, useState } from "react";
import { XIcon } from "@phosphor-icons/react";

import { TAG_PROBLEMS } from "@/components/content/media-chosen";
import { useMedia } from "@/components/content/media-space";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton, useProblem } from "@/components/ui/form";
import { Select } from "@/components/ui/select";
import { Status } from "@/components/ui/status";
import { TextArea } from "@/components/ui/text-area";
import { languageName } from "@/lib/languages";
import { thingName } from "@/lib/problems";

const TOO_LONG = "It has at most 500 characters, and only ones that can be shown.";
const WORDS = {
  ...thingName("file", 160),
  tags: Object.fromEntries(Object.entries(TAG_PROBLEMS).map(([code, text]) => [code, [text, "Check the tags"]])),
  note: {
    too_long: ["Use at most 2000 characters.", "Shorten the note"],
    invalid_characters: ["This note has characters that cannot be shown.", "Type the note again"],
  },
};

const clean = (tag) => tag.trim().replace(/\s+/g, " ").toLowerCase();

/** Tags as small rows with a cross, and a field for the next one. Enter or a comma adds it. */
function Tags({ tags, onChange, known }) {
  const input = useRef(null);
  const problem = useProblem("tags");
  function add() {
    const more = input.current.value.split(",").map(clean).filter(Boolean);
    if (more.length) onChange([...new Set([...tags, ...more])]);
    input.current.value = "";
  }
  return (
    <div className="flex flex-col gap-2">
      <Field
        ref={input}
        label="Tags"
        name="tags"
        hint="For finding files. Enter adds one."
        list="known-tags"
        problem={problem}
        onKeyDown={(event) => {
          if (event.key !== "Enter" && event.key !== ",") return;
          if (event.key === "Enter" && !event.currentTarget.value.trim()) return;
          event.preventDefault();
          add();
        }}
        onBlur={add}
      />
      <datalist id="known-tags">
        {known.map(({ name }) => (
          <option key={name} value={name} />
        ))}
      </datalist>
      {tags.length > 0 && (
        <ul aria-label="Tags of this file" className="flex flex-wrap gap-2">
          {tags.map((tag) => (
            <li key={tag} className="flex items-center rounded-md bg-subtle pl-2.5 text-sm">
              <span className="wrap-anywhere">{tag}</span>
              <button
                type="button"
                aria-label={`Remove the tag ${tag}`}
                onClick={() => onChange(tags.filter((other) => other !== tag))}
                className="grid size-8 shrink-0 place-items-center rounded-md text-muted hover:text-foreground max-md:size-11 pointer-coarse:size-11"
              >
                <XIcon size={12} aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

const Texts = (props) => <TextArea id={props.name} rows={2} problem={useProblem(props.name)} {...props} />;

const wordsOf = ({ name, note, tags, descriptions, captions }) =>
  JSON.stringify([name, note, tags, ...[descriptions, captions].map((texts) => Object.entries(texts).sort())]);

/** Everything about a file that a person writes. */
export function MediaWords({ file: now, languages, onSaved }) {
  const { base, tree } = useMedia();
  const main = languages.find(({ main }) => main).code;
  const [language, setLanguage] = useState(main);
  // The page renews itself while somebody writes. What is sent belongs to the file as it stands in the fields.
  const [file, setFile] = useState(now);
  const [tags, setTags] = useState(file.tags);
  const [typed, setTyped] = useState(0);
  const [round, setRound] = useState(0);
  const [saved, setSaved] = useState(false);
  const sent = useRef(0);
  const change = () => setTyped((count) => count + 1);

  if (now.revision > file.revision) {
    const same = wordsOf(now) === wordsOf(file);
    // With other words and something typed, the old revision stays, and the server says that somebody was faster.
    if (same || !typed) setFile(now);
    if (!same && !typed) {
      setTags(now.tags);
      setRound(round + 1);
    }
  }
  const shows = ["image", "video"].includes(file.kind);
  const several = languages.length > 1;
  const inLanguage = (texts, values, start) =>
    Object.fromEntries(languages.map(({ code }) => [code, values[`${start}-${code}`] ?? texts[code] ?? ""]));

  return (
    <Form
      key={round}
      method="PATCH"
      path={`${base}/media/${file.id}`}
      words={WORDS}
      onChange={({ target }) => target.name !== "texts-language" && change()}
      prepare={({ name, note, ...values }) => {
        sent.current = typed;
        return {
          name,
          note,
          tags,
          descriptions: inLanguage(file.descriptions, values, "shows"),
          captions: inLanguage(file.captions, values, "caption"),
          revision: file.revision,
        };
      }}
      explain={(error) =>
        (error.fields?.descriptions && { name: `shows-${language}`, text: TOO_LONG }) ||
        (error.fields?.captions && { name: `caption-${language}`, text: TOO_LONG })
      }
      onDone={(data) => {
        setFile(data);
        setTags(data.tags);
        // What was typed while it was saved is not saved yet.
        setTyped((count) => (count === sent.current ? 0 : count));
        setSaved(true);
        onSaved();
      }}
      className="max-w-[560px] gap-5"
    >
      <FormField
        as={Field}
        label="Name"
        name="name"
        defaultValue={file.name}
        hint="Only people in this project see it. The address stays the same."
      />
      {several && (
        <Select
          label="Language of the texts"
          name="texts-language"
          value={language}
          onChange={({ target }) => setLanguage(target.value)}
          options={languages.map(({ code }) => [code, languageName(code)])}
        />
      )}
      {languages.map(({ code }) => (
        <div key={code} hidden={code !== language} className="flex flex-col gap-5 [&[hidden]]:hidden">
          {shows && (
            <Texts
              label={several ? `What it shows, in ${languageName(code)}` : "What it shows"}
              name={`shows-${code}`}
              lang={code}
              maxLength={500}
              defaultValue={file.descriptions[code] ?? ""}
              hint="Screen readers say this. Leave it empty when it is only decoration."
            />
          )}
          <Texts
            label={several ? `Caption, in ${languageName(code)}` : "Caption"}
            name={`caption-${code}`}
            lang={code}
            maxLength={500}
            defaultValue={file.captions[code] ?? ""}
            hint="Websites can show it below the file."
          />
        </div>
      ))}
      <Tags
        tags={tags}
        onChange={(next) => {
          setTags(next);
          change();
        }}
        known={tree.tags}
      />
      <Texts
        label="Note"
        name="note"
        maxLength={2000}
        defaultValue={file.note}
        hint="Only for this project, for example who took the picture. Websites never get it."
      />
      <div className="flex flex-wrap items-center gap-3">
        <SubmitButton working="Saving...">Save</SubmitButton>
        {/* Here and not above the title, which can be far out of sight. */}
        <span role="status">{saved && !typed && <Status tone="success">Saved.</Status>}</span>
      </div>
    </Form>
  );
}
