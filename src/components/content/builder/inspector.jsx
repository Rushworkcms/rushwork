"use client";

import { useRef, useState } from "react";
import { Tabs } from "radix-ui";

import { KindIcon } from "@/components/content/builder/kinds";
import { Editing, FieldInput } from "@/components/content/fields";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Choice } from "@/components/ui/choice";
import { Facts } from "@/components/ui/facts";
import { Field } from "@/components/ui/field";
import { Note } from "@/components/ui/note";
import { Select } from "@/components/ui/select";
import { exampleOf } from "@/lib/api-answer";
import { cn } from "@/lib/cn";
import { MEDIA_KINDS } from "@/lib/media";
import { allowedBlocks, BLOCK_RULES, largestHeading } from "@/lib/rich-text";
import { formWords, keyOf } from "@/lib/shapes";
import { conversionOf, freeKey, isOtherKind, mayDecide, startWords, withKind, withSettings } from "@/lib/types";

export const INSPECTOR_TABS = ["General", "Rules", "Appearance", "API"];
const numberOf = (text) => (text.trim() === "" ? null : Number(text));
const toggled = (list, one, on) => (on ? [...list, one] : list.filter((other) => other !== one));
/** A group with a heading of its own, apart from the rows above it. */
const Rule = ({ children }) => <div className="border-t pt-4">{children}</div>;

/** The values of inputs stay as they were typed. Each input starts with what the field holds. */
function NumberInput({ value, onChange, whole = true, ...props }) {
  return (
    <Field
      type="number"
      step={whole ? 1 : "any"}
      min={0}
      defaultValue={value ?? ""}
      onChange={({ target }) => onChange(numberOf(target.value))}
      {...props}
    />
  );
}

const Pair = ({ children }) => <div className="grid grid-cols-2 items-end gap-4">{children}</div>;

function Options({ options, kept, onChange }) {
  const list = useRef(null);
  const change = (place, option) => onChange(options.map((other, index) => (index === place ? option : other)));
  function rename(place, name) {
    const { key, name: before } = options[place];
    // The name in the API follows until somebody published it, because entries hold it.
    const follows = !kept.includes(key) && key === keyOf(before);
    change(place, { key: follows ? keyOf(name) : key, name });
  }
  return (
    <div role="group" aria-label="Options" className="flex flex-col gap-2">
      <span className="font-medium">Options</span>
      <p className="text-sm text-muted">Name the meaning, such as Strong or Quiet, not a color or a size.</p>
      <ol ref={list} className="flex flex-col gap-3">
        {options.map((option, place) => (
          <li key={place} className="flex items-start gap-2">
            <Field
              label={`Option ${place + 1}`}
              hideLabel
              name={`f-option-${place}`}
              value={option.name}
              onChange={({ target }) => rename(place, target.value)}
            >
              <span className="mt-1 block font-mono text-sm text-muted">{option.key}</span>
            </Field>
            <Button
              variant="ghost"
              aria-label={`Remove ${option.name || `option ${place + 1}`}`}
              onClick={() => onChange(options.filter((_, index) => index !== place))}
            >
              Remove
            </Button>
          </li>
        ))}
      </ol>
      <Button
        size="compact"
        className="self-start"
        onClick={() => {
          onChange([...options, { key: "", name: "" }]);
          requestAnimationFrame(() => list.current?.querySelector("li:last-child input")?.focus());
        }}
      >
        Add option
      </Button>
    </div>
  );
}

const WHICH = {
  reference: ["types", "Which types may be chosen"],
  component: ["component", "Which component"],
  blocks: ["components", "Which components may be added"],
};

function Chosen({ shape, types, self, onChange }) {
  const [name, legend] = WHICH[shape.kind];
  const component = shape.kind !== "reference";
  const offered = types.filter(({ kind, key }) => (kind === "component") === component && !(component && key === self));
  const single = shape.kind === "component";
  if (!offered.length) {
    return (
      <p className="text-muted">
        {component
          ? "There is no other component yet. Create one first."
          : "There is no type with entries yet. Create one first."}
      </p>
    );
  }
  const chosen = [shape[name]].flat();
  return (
    <fieldset>
      <legend className="mb-1 font-medium">{legend}</legend>
      {offered.map(({ key, name: label }) => (
        <CheckRow
          key={key}
          type={single ? "radio" : "checkbox"}
          name="f-chosen"
          label={label}
          detail={key}
          checked={chosen.includes(key)}
          onChange={({ target }) => onChange({ [name]: single ? key : toggled(chosen, key, target.checked) })}
        />
      ))}
    </fieldset>
  );
}

const MANY = {
  reference: "An editor can choose several entries and put them in an order.",
  media: "An editor can choose several files and put them in an order.",
  component: "An editor can add it several times and put them in an order.",
  choice: "An editor can choose several options.",
};

/** Why "More than one" is as it is, for a field that entries already have. */
function manyWords({ shape }, before, kinds) {
  if (before && before.shape.kind !== shape.kind)
    return "One at first. After you publish this kind, it can take several.";
  const way = before && before.shape.many !== shape.many && conversionOf(before, shape, kinds);
  return way ? `${way.explanation}${way.loses ? " Rushwork keeps the others." : ""}` : MANY[shape.kind];
}

/** The rules that the registry names for this kind, in one order for all kinds. */
function Rules({ field, kind, kinds, type, types, before, set, setShape, update }) {
  const { shape } = field;
  const has = (rule) => kind.rules.includes(rule);
  const component = type.kind === "component";
  const languages = !component && !(before && type.entries > 0 && before.shape.kind === "slug");
  return (
    <>
      <div>
        <CheckRow
          label="Needed to publish"
          why="A draft can be saved without it."
          checked={field.required}
          onChange={({ target }) => update({ required: target.checked })}
        />
        {!component && (
          <CheckRow
            label="Different in each language"
            why={
              languages
                ? "Without this, the value of the main language counts for all."
                : "The languages of an address can change only while the type has no entries."
            }
            checked={field.localized}
            disabled={!languages}
            onChange={({ target }) => update({ localized: target.checked })}
          />
        )}
        {type.kind === "collection" && kind.settings.includes("unique") && (
          <CheckRow
            label="No two entries the same"
            why={
              field.settings.default === undefined
                ? "Rushwork first checks the entries that exist. The rule starts when that check has passed."
                : "Not possible with a value to start with, because every new entry would have the same one."
            }
            checked={field.settings.unique ?? false}
            disabled={field.settings.default !== undefined && !field.settings.unique}
            onChange={({ target }) => set({ unique: target.checked })}
          />
        )}
      </div>
      {shape.kind === "slug" && (
        <p className="text-sm text-muted">
          Two entries of one type never have the same address. This rule is always on.
        </p>
      )}
      {has("options") && (
        <Options
          options={shape.options}
          kept={before?.shape.options?.map(({ key }) => key) ?? []}
          onChange={(options) => setShape({ options })}
        />
      )}
      {has("kinds") && (
        <fieldset>
          <legend className="mb-1 font-medium">Which files may be chosen</legend>
          {Object.entries(MEDIA_KINDS).map(([key, [, name, formats]]) => (
            <CheckRow
              key={key}
              label={name}
              why={formats}
              checked={shape.kinds.includes(key)}
              onChange={({ target }) => setShape({ kinds: toggled(shape.kinds, key, target.checked) })}
            />
          ))}
        </fieldset>
      )}
      {(has("types") || has("component") || has("components")) && (
        <Chosen shape={shape} types={types} self={type.key} onChange={setShape} />
      )}
      {has("many") && (
        <CheckRow
          label="More than one"
          why={manyWords(field, before, kinds)}
          checked={shape.many}
          disabled={Boolean(before) && before.shape.kind !== shape.kind}
          onChange={({ target }) =>
            setShape({ many: target.checked, ...(!target.checked && { fewest: null, most: null }) })
          }
        />
      )}
      {has("once") && (
        <CheckRow
          label="Each entry only once"
          why="Two entries cannot choose the same one, such as one page for each product. Drafts count too."
          checked={shape.once ?? false}
          onChange={({ target }) => setShape({ once: target.checked })}
        />
      )}
      {has("fewest") && (shape.many || shape.kind === "blocks") && (
        <Pair>
          <NumberInput
            label="Fewest, optional"
            name="f-fewest"
            value={shape.fewest}
            onChange={(fewest) => setShape({ fewest })}
          />
          <NumberInput
            label="Most, optional"
            name="f-most-items"
            min={1}
            value={shape.most}
            onChange={(most) => setShape({ most })}
          />
        </Pair>
      )}
      {has("shortest") && (
        <Pair>
          <NumberInput
            label="Shortest, optional"
            name="f-shortest"
            value={shape.shortest}
            onChange={(shortest) => setShape({ shortest })}
          />
          <NumberInput
            label="Longest, optional"
            name="f-longest"
            min={1}
            max={shape.kind === "text" ? 1000 : 50000}
            value={shape.longest}
            onChange={(longest) => setShape({ longest })}
          />
        </Pair>
      )}
      {has("pattern") && (
        <>
          <Field
            label="Pattern, optional"
            hint="A regular expression that the whole value has to match."
            name="f-pattern"
            maxLength={200}
            spellCheck={false}
            autoCapitalize="none"
            className="font-mono"
            value={shape.pattern?.matches ?? ""}
            onChange={({ target }) =>
              setShape({
                pattern: target.value ? { matches: target.value, help: shape.pattern?.help ?? "" } : null,
              })
            }
          />
          {shape.pattern && (
            <Field
              label="What editors read when it does not match"
              name="f-pattern-help"
              maxLength={160}
              value={shape.pattern.help}
              onChange={({ target }) => setShape({ pattern: { ...shape.pattern, help: target.value } })}
            />
          )}
        </>
      )}
      {has("whole") && (
        <CheckRow
          label="Whole numbers only"
          checked={shape.whole}
          onChange={({ target }) => setShape({ whole: target.checked })}
        />
      )}
      {has("places") && (
        <NumberInput
          label="Decimal places"
          hint="At most 18 digits in all. Websites get it as text, so every digit stays."
          name="f-places"
          max={6}
          value={shape.places}
          onChange={(places) => setShape({ places: places ?? 0 })}
        />
      )}
      {has("least") && (
        <Pair>
          {[
            ["Least, optional", "least"],
            ["Most, optional", "most"],
          ].map(([label, name]) =>
            shape.kind === "decimal" ? (
              <Field
                key={name}
                label={label}
                name={`f-${name}`}
                inputMode="decimal"
                value={shape[name] ?? ""}
                onChange={({ target }) => setShape({ [name]: target.value.trim() || null })}
              />
            ) : (
              <NumberInput
                key={name}
                label={label}
                name={`f-${name}`}
                min={undefined}
                whole={false}
                value={shape[name]}
                onChange={(value) => setShape({ [name]: value })}
              />
            ),
          )}
        </Pair>
      )}
      {has("blocks") && <TextRules shape={shape} setShape={setShape} />}
    </>
  );
}

function TextRules({ shape, setShape }) {
  const allowed = allowedBlocks(shape);
  const earlier = (shape.form ?? "earlier") === "earlier";
  return (
    <>
      <Rule>
        <fieldset aria-describedby="f-blocks-hint">
          <legend className="float-left mb-1 w-full font-medium">Blocks that editors may use</legend>
          <p id="f-blocks-hint" className="clear-both text-sm text-muted">
            Text is always allowed, with bold, italic, strikethrough, code and links.
          </p>
          <div className="grid grid-cols-2 gap-x-4 pt-1">
            {BLOCK_RULES.map(([kind, name]) => {
              const refused = earlier && ["checklist", "image", "table"].includes(kind);
              return (
                <CheckRow
                  key={kind}
                  label={name}
                  why={refused ? "Not in the earlier form" : undefined}
                  checked={allowed.includes(kind)}
                  disabled={refused && !allowed.includes(kind)}
                  onChange={({ target }) => setShape({ blocks: toggled(allowed, kind, target.checked) })}
                />
              );
            })}
          </div>
        </fieldset>
      </Rule>
      {allowed.includes("header") && (
        <Select
          label="Largest heading"
          name="f-heading"
          hint="Heading 1 is the title of your page, so it belongs to the website."
          value={largestHeading(shape)}
          options={[2, 3, 4].map((level) => [level, `Heading ${level}`])}
          onChange={({ target }) => setShape({ largest_heading: Number(target.value) })}
        />
      )}
      <NumberInput
        label="Most characters, optional"
        name="f-longest"
        min={1}
        value={shape.longest}
        onChange={(longest) => setShape({ longest })}
      />
    </>
  );
}

function StartValue({ field, base, types, set }) {
  const { shape, settings } = field;
  const label = "Value to start with";
  const hint = "Filled in when an entry is created.";
  if (settings.unique && settings.default === undefined) {
    return (
      <div className="flex flex-col gap-1">
        <span className="font-medium">{label}</span>
        <p className="text-sm text-muted">Not possible here, because no two entries may have the same value.</p>
      </div>
    );
  }
  if (shape.kind === "yes_no") {
    return (
      <div className="flex flex-col gap-2">
        <Choice
          label={label}
          name="f-default"
          defaultValue={settings.default === undefined ? "" : String(settings.default)}
          options={[
            ["false", "No"],
            ["true", "Yes"],
            ["", "Empty"],
          ]}
          onChange={(value) => set({ default: value === "" ? undefined : value === "true" })}
        />
        <p className="text-sm text-muted">{hint}</p>
      </div>
    );
  }
  const editing = {
    base,
    types,
    problems: [],
    disabled: false,
    mayUpload: false,
    change: (_, value) => set({ default: value }),
  };
  const about = { name: `${label}, optional`, help: hint, shape, settings: { unit: settings.unit } };
  return (
    <Editing value={editing}>
      <FieldInput field={about} path={["f-default"]} value={settings.default} />
    </Editing>
  );
}

/** Shows a field only beside a certain value of another one. */
function Condition({ field, fields, set }) {
  const when = field.settings.visible_when;
  const offered = mayDecide(field, fields);
  const source = offered.find(({ key }) => key === when?.field);
  const first = (other) => ({
    field: other.key,
    is: other.shape.kind === "yes_no" ? true : other.shape.options.slice(0, 1).map(({ key }) => key),
  });
  if (!when && !offered.length) {
    return (
      <div className="flex flex-col gap-1">
        <span className="font-medium">Show this field</span>
        <p className="text-sm text-muted">
          Always. Add a field of the kind Yes or no or Choice, with the same setting for languages, and it can decide.
        </p>
      </div>
    );
  }
  return (
    <>
      <Select
        label="Show this field"
        name="f-when"
        value={when ? "when" : ""}
        options={[
          ["", "Always"],
          ["when", "Only when another field has a value"],
        ]}
        onChange={({ target }) => set({ visible_when: target.value ? first(offered[0]) : undefined })}
      />
      {when && (
        <>
          <Select
            label="Field"
            name="f-when-field"
            value={when.field}
            options={[
              ...(source ? [] : [[when.field, `${when.field}, cannot decide any more`]]),
              ...offered.map(({ key, name }) => [key, name]),
            ]}
            onChange={({ target }) => set({ visible_when: first(offered.find(({ key }) => key === target.value)) })}
          />
          {source?.shape.kind === "yes_no" && (
            <Choice
              key={when.field}
              label="Has the value"
              name="f-when-is"
              defaultValue={String(when.is)}
              options={[
                ["true", "Yes"],
                ["false", "No"],
              ]}
              onChange={(value) => set({ visible_when: { ...when, is: value === "true" } })}
            />
          )}
          {source?.shape.kind === "choice" && (
            <fieldset>
              <legend className="mb-1 font-medium">Has one of these values</legend>
              {source.shape.options.map(({ key, name }) => (
                <CheckRow
                  key={key}
                  label={name}
                  checked={[when.is].flat().includes(key)}
                  onChange={({ target }) =>
                    set({ visible_when: { ...when, is: toggled([when.is].flat(), key, target.checked) } })
                  }
                />
              ))}
            </fieldset>
          )}
          <p className="text-sm text-muted">
            While it is hidden, it is not needed and websites do not get it. A value that was written stays in the
            draft.
          </p>
        </>
      )}
    </>
  );
}

function Appearance({ field, fields, kind, base, types, set }) {
  const { settings } = field;
  const has = (setting) => kind.settings.includes(setting);
  const sections = [...new Set(fields.map(({ settings }) => settings.section).filter(Boolean))];
  return (
    <>
      {has("default") && <StartValue field={field} base={base} types={types} set={set} />}
      {has("placeholder") && (
        <Field
          label="Example inside the empty field, optional"
          name="f-placeholder"
          maxLength={80}
          value={settings.placeholder ?? ""}
          onChange={({ target }) => set({ placeholder: target.value })}
        />
      )}
      {has("unit") && (
        <Field
          label="Unit, optional"
          hint="Stands beside the value, such as KES or kg."
          name="f-unit"
          maxLength={20}
          value={settings.unit ?? ""}
          onChange={({ target }) => set({ unit: target.value })}
        />
      )}
      {has("section") && (
        <Field
          label="Section, optional"
          hint="Fields with the same section stand together under its name."
          name="f-section"
          maxLength={80}
          list="f-sections"
          value={settings.section ?? ""}
          onChange={({ target }) => set({ section: target.value })}
        >
          <datalist id="f-sections">
            {sections.map((section) => (
              <option key={section} value={section} />
            ))}
          </datalist>
        </Field>
      )}
      {has("width") && (
        <Choice
          label="Width in the form"
          name="f-width"
          defaultValue={settings.width ?? "full"}
          options={[
            ["full", "Full"],
            ["half", "Half"],
          ]}
          onChange={(width) => set({ width: width === "full" ? undefined : width })}
        />
      )}
      {has("visible_when") && <Condition field={field} fields={fields} set={set} />}
    </>
  );
}

const FORMS = [
  [
    "blocks",
    "Blocks, with formatted text in pieces",
    "Blocks in the form that Editor.js uses. There is no HTML in the answer, so no script can hide in it.",
  ],
  [
    "html",
    "Blocks, with formatted text as HTML",
    "For ready-made programs that show Editor.js blocks. Rushwork writes the HTML itself from the pieces, with only b, i, s, code, br and a.",
  ],
  [
    "earlier",
    "The earlier form",
    "For a website that was made before blocks existed. It has no checklists, pictures or tables, so editors cannot use those until you change this.",
  ],
];

export function Example({ value, label = "For example" }) {
  return (
    <figure className="flex flex-col gap-2">
      <figcaption className="font-medium">{label}</figcaption>
      <pre
        tabIndex={0}
        aria-label={label}
        className="overflow-x-auto rounded-md bg-subtle px-3.5 py-3 font-mono text-sm leading-relaxed"
      >
        {JSON.stringify(value, null, 2)}
      </pre>
    </figure>
  );
}

function ApiPart({ field, kind, type, types, set, setShape }) {
  const { settings, shape } = field;
  const form = shape.form ?? "earlier";
  return (
    <>
      {kind.settings.includes("private") ? (
        <CheckRow
          label="Private"
          why={`Websites, API keys, apps and webhooks never get it. Everyone who may read content in Rushwork still sees it. ${
            shape.kind === "media"
              ? "Files that websites showed before stay public, until you make them private in Media."
              : "Do not keep passwords here."
          }`}
          checked={settings.private ?? false}
          onChange={({ target }) => set({ private: target.checked, ...(target.checked && { filter: undefined }) })}
        />
      ) : (
        <p className="text-sm text-muted">Websites find an entry by its address, so an address cannot be private.</p>
      )}
      {type.kind === "collection" && kind.settings.includes("filter") && (
        <CheckRow
          label="Filter and sort"
          why={
            settings.private
              ? "Not possible for a private field."
              : "Rushwork prepares this field, so websites get an answer quickly with many entries too."
          }
          checked={settings.filter ?? false}
          disabled={settings.private && !settings.filter}
          onChange={({ target }) => set({ filter: target.checked })}
        />
      )}
      {settings.private ? (
        <div className="flex flex-col gap-1">
          <span className="font-medium">What websites get</span>
          <p className="text-sm text-muted">
            Nothing. A request that names this field gets the same answer as for a field that does not exist.
          </p>
        </div>
      ) : (
        <>
          {kind.rules.includes("form") && (
            <Rule>
              <fieldset>
                <legend className="float-left mb-1 w-full font-medium">What websites get</legend>
                <div className="clear-both">
                  {FORMS.map(([value, name, why]) => (
                    <CheckRow
                      key={value}
                      type="radio"
                      name="f-form"
                      label={name}
                      why={why}
                      checked={form === value}
                      onChange={() => setShape({ form: value })}
                    />
                  ))}
                </div>
              </fieldset>
            </Rule>
          )}
          <Example
            label={kind.rules.includes("form") ? "For example" : "What websites get, for example"}
            value={{ [field.key || "field"]: exampleOf(field, types) }}
          />
        </>
      )}
    </>
  );
}

const WORDS = formWords("field");
const keyProblem = (key, others) => {
  if (!key) return WORDS.key.required[0];
  if (!/^[a-z][a-z0-9_]{0,39}$/.test(key)) return WORDS.key.invalid_key[0];
  const same = others.find((other) => other.key === key);
  return same && (same.retired ? WORDS.key.retired : WORDS.key.taken)[0];
};

/** The kinds that a published field can get. The others could do nothing with the values that are there. */
function ChangeKind({ field, before, kinds, version, onUse, onCancel }) {
  const [chosen, setChosen] = useState(field.shape.kind);
  const now = kinds[before.shape.kind];
  const offered = [
    ...now.conversions.filter(({ many }) => many === undefined).map(({ kind, explanation }) => [kind, explanation]),
    [now.kind, `As in version ${version}.`],
  ];
  return (
    <section aria-label={`Change the kind of ${field.name}`} className="flex flex-col gap-5">
      <div>
        <h2 className="text-lg leading-[1.4] font-medium wrap-anywhere">Change the kind of {field.name}</h2>
        <p className="mt-1 text-sm text-muted">
          Development has {now.name} in version {version}.
        </p>
      </div>
      <fieldset>
        <legend className="sr-only">New kind</legend>
        {offered.map(([key, why]) => (
          <CheckRow
            key={key}
            type="radio"
            name="f-kind"
            autoFocus={key === chosen}
            label={
              <span className="flex items-center gap-2">
                <KindIcon kind={key} />
                {kinds[key].name}
              </span>
            }
            why={why}
            checked={chosen === key}
            onChange={() => setChosen(key)}
          />
        ))}
      </fieldset>
      <p className="text-sm text-muted">
        Another kind could not read the values. For that, add a new field and retire this one.
      </p>
      <div className="flex flex-wrap gap-3">
        <Button onClick={() => onUse(kinds[chosen])}>Use this kind</Button>
        <Button onClick={onCancel}>Cancel</Button>
      </div>
    </section>
  );
}

function General({ field, others, kind, kinds, before, type, onChange, onKey, onDuplicate, onRetire, onKind }) {
  const renamed = before && before.key !== field.key;
  const other = before && isOtherKind(field, before);
  const mayTurn = before && kinds[before.shape.kind]?.conversions.some(({ many }) => many === undefined);
  return (
    <>
      <Field
        label="Name"
        name="f-name"
        maxLength={80}
        hint={before ? undefined : "What editors see above the field."}
        value={field.name}
        problem={field.name.trim() ? undefined : WORDS.name.required[0]}
        onChange={({ target }) => {
          // The name in the API follows until somebody writes another one.
          const follows = !before && field.key === freeKey(field.name, others);
          onChange({ name: target.value }, follows ? freeKey(target.value, others) : undefined);
        }}
      />
      <Field
        label="API name"
        name="f-key"
        maxLength={40}
        hint={
          before
            ? "What websites use. A new one reaches them when you publish or release."
            : "Made from the name until you change it."
        }
        spellCheck={false}
        autoCapitalize="none"
        className="font-mono"
        value={field.key}
        problem={keyProblem(field.key, others)}
        onChange={({ target }) => onKey(target.value)}
      />
      <div className="flex flex-col gap-2">
        <span className="font-medium">Kind</span>
        {renamed && (
          <p className="text-sm text-muted">
            This field was called <span className="font-mono">{before.key}</span> until version {type.version}. Websites
            get the new name when you publish or release.
          </p>
        )}
        {other && (
          <p className="text-sm text-muted">
            {kinds[before.shape.kind].name}
            {"many" in before.shape && (before.shape.many ? " with several values" : " with one value")} in version{" "}
            {type.version}. Values that exist are converted when they are read. The entries themselves are not
            rewritten.
          </p>
        )}
        <span className="flex min-h-9 flex-wrap items-center justify-between gap-x-4 gap-y-2">
          <span className="flex items-center gap-2">
            <KindIcon kind={kind.kind} />
            {kind.name}
          </span>
          {mayTurn && (
            <Button size="compact" data-kind onClick={onKind}>
              Change kind
            </Button>
          )}
        </span>
        <p className="text-sm text-muted">{kind.explanation}</p>
      </div>
      <Field
        label="Help for editors, optional"
        hint="One sentence under the name of the field."
        name="f-help"
        maxLength={160}
        value={field.help}
        onChange={({ target }) => onChange({ help: target.value })}
      />
      <div className="flex flex-wrap gap-3 border-t pt-4">
        {field.shape.kind !== "slug" && (
          <Button size="compact" onClick={onDuplicate}>
            Duplicate
          </Button>
        )}
        <Button size="compact" onClick={onRetire}>
          {before ? "Retire field" : "Remove field"}
        </Button>
      </div>
    </>
  );
}

/** The same facts for somebody who may only look. */
function Read({ field, words }) {
  const { shape, settings } = field;
  const when = settings.visible_when;
  const inside = [shape.types, shape.components, shape.component].flat().filter(Boolean);
  const rows = [
    ["Needed to publish", field.required ? "Yes" : "No"],
    ["Languages", field.localized ? "Different in each" : "The same in all"],
    ["Help", field.help],
    ["Several", "many" in shape && (shape.many ? "Yes" : "No")],
    ["Each entry only once", shape.once && "Yes"],
    ["No two entries the same", settings.unique && "Yes"],
    ["Options", shape.options?.map(({ name }) => name).join(", ")],
    ["Files", shape.kinds?.map((kind) => MEDIA_KINDS[kind][1]).join(", ")],
    [
      shape.kind === "reference" ? "Types" : "Components",
      inside.map((key) => words.types[key]?.name ?? key).join(", "),
    ],
    ["Decimal places", shape.places],
    ["Shortest", shape.shortest],
    ["Longest", shape.longest],
    ["Fewest", shape.fewest],
    ["Least", shape.least],
    ["Most", shape.most],
    ["Pattern", shape.pattern?.help],
    ["Unit", settings.unit],
    ["Section", settings.section],
    ["Starts as", settings.default !== undefined && startWords(settings.default, shape)],
    ["Shown when", when && words.fields.find(({ key }) => key === when.field)?.name],
    ["Filter and sort", settings.filter && "Yes"],
    ["Private", settings.private && "Yes, never on websites"],
  ];
  return <Facts rows={rows.filter(([, value]) => value || value === 0)} />;
}

/**
 * The settings of one field. Nothing is sent from here: `onChange(changes, key)` gives the parts of the field that are
 * new to the draft on the page. `before` is the field in the published version, and nothing for a new one.
 */
export function Inspector({ field, fields, before, base, type, words, mayChange, tab, onTab, onChange, ...actions }) {
  const [turning, setTurning] = useState(false);
  const box = useRef(null);
  const kind = words.kinds[field.shape.kind];
  const others = fields.filter(({ uid }) => uid !== field.uid);
  const setShape = (changes) => onChange({ shape: { ...field.shape, ...changes } });
  const set = (changes) => onChange({ settings: withSettings(field, changes).settings });
  const types = Object.values(words.types);
  const part = { field, fields, kind, kinds: words.kinds, type, before, base, setShape, set, update: onChange };
  const pages = {
    General: <General {...part} {...actions} others={others} onChange={onChange} onKind={() => setTurning(true)} />,
    Rules: <Rules {...part} types={types} />,
    Appearance: <Appearance {...part} types={words.types} />,
    API: <ApiPart {...part} types={words.types} />,
  };

  function stopTurning() {
    setTurning(false);
    requestAnimationFrame(() => box.current?.querySelector("[data-kind]")?.focus());
  }
  if (turning && before && mayChange && !field.retired) {
    return (
      <div ref={box}>
        <ChangeKind
          {...{ field, before }}
          kinds={words.kinds}
          version={type.version}
          onCancel={stopTurning}
          onUse={(chosen) => {
            if (chosen.kind !== field.shape.kind) onChange(withKind(field, chosen, before));
            stopTurning();
          }}
        />
      </div>
    );
  }

  return (
    <section ref={box} aria-label={`Settings of ${field.name || "the field"}`} className="flex flex-col gap-5">
      <div>
        <h2 className="text-lg leading-[1.4] font-medium wrap-anywhere">{field.name || "No name yet"}</h2>
        <p className="mt-1 flex items-center gap-2 text-sm text-muted">
          <KindIcon kind={field.shape.kind} />
          <span className="min-w-0 wrap-anywhere">
            {kind?.name ?? field.shape.kind}, <span className="font-mono">{field.key}</span> in the API
          </span>
        </p>
      </div>
      {field.retired ? (
        <div className="flex flex-col items-start gap-4">
          <Note tone="wait">Retired in this draft. Nothing changes for editors until you publish.</Note>
          {mayChange && <Button onClick={actions.onRestore}>Bring back</Button>}
        </div>
      ) : !mayChange ? (
        <Read field={field} words={words} />
      ) : (
        <Tabs.Root value={tab} onValueChange={onTab} className="flex flex-col gap-5">
          <Tabs.List aria-label="Settings of the field" className="flex gap-1 overflow-x-auto border-b">
            {INSPECTOR_TABS.map((name) => (
              <Tabs.Trigger
                key={name}
                value={name}
                className={cn(
                  "min-h-10 shrink-0 border-b-2 border-transparent px-2 text-sm font-medium text-muted hover:text-foreground focus-visible:-outline-offset-2 max-md:min-h-11 pointer-coarse:min-h-11",
                  "data-[state=active]:border-foreground data-[state=active]:text-foreground",
                )}
              >
                {name}
              </Tabs.Trigger>
            ))}
          </Tabs.List>
          {INSPECTOR_TABS.map((name) => (
            <Tabs.Content key={name} value={name} className="flex flex-col gap-5 rounded-md">
              {pages[name]}
            </Tabs.Content>
          ))}
        </Tabs.Root>
      )}
    </section>
  );
}
