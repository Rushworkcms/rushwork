"use client";

import { useRef, useState } from "react";

import { NameAndKey } from "@/components/content/content-types";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton, useProblem } from "@/components/ui/form";
import { Select } from "@/components/ui/select";
import { MEDIA_KINDS } from "@/lib/media";
import { formWords, keyOf, KINDS } from "@/lib/shapes";

const number = (text) => (text === "" || text === undefined ? null : Number(text));

/** What the server stores for a field, from the inputs of the form and the lists beside them. */
function shapeOf(kind, values, lists) {
  const many = values.many === "true";
  switch (kind) {
    case "text":
    case "long_text":
      return { kind, longest: number(values.longest) };
    case "decimal":
      return { kind, places: Number(values.places), least: values.least || null, most: values.most || null };
    case "number":
      return { kind, whole: values.whole === "true", least: number(values.least), most: number(values.most) };
    case "choice":
      return { kind, options: lists.options.map(({ key, name }) => ({ key: key ?? keyOf(name), name })), many };
    case "media":
      return { kind, kinds: lists.chosen, many };
    case "reference":
      return { kind, types: lists.chosen, many };
    case "component":
      return { kind, component: lists.chosen[0] ?? "", many };
    case "blocks":
      return { kind, components: lists.chosen };
    default:
      return { kind };
  }
}

function Options({ options, setOptions }) {
  const list = useRef(null);
  const change = (place, name) =>
    setOptions(options.map((option, index) => (index === place ? { ...option, name } : option)));
  return (
    <div role="group" aria-label="Options" className="flex flex-col gap-2">
      <span className="font-medium">Options</span>
      <p className="text-sm text-muted">Name the meaning, such as Strong or Quiet, not a color or a size.</p>
      <ol ref={list} className="flex flex-col gap-3">
        {options.map((option, place) => (
          <li key={option.id} className="flex items-start gap-2">
            <Field
              label={`Option ${place + 1}`}
              hideLabel
              name={`option-${option.id}`}
              value={option.name}
              onChange={({ target }) => change(place, target.value)}
            >
              <span className="mt-1 block font-mono text-sm text-muted">{option.key ?? keyOf(option.name)}</span>
            </Field>
            <Button
              variant="ghost"
              aria-label={`Remove ${option.name || `option ${place + 1}`}`}
              onClick={() => setOptions(options.filter((_, index) => index !== place))}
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
          setOptions([...options, { id: crypto.randomUUID(), name: "" }]);
          requestAnimationFrame(() => list.current?.querySelector("li:last-child input")?.focus());
        }}
      >
        Add option
      </Button>
    </div>
  );
}

function Chosen({ kind, types, chosen, setChosen }) {
  const component = kind !== "reference";
  const offered = types.filter((type) => (type.kind === "component") === component);
  const words = {
    reference: "Which types may be chosen",
    component: "Which component",
    blocks: "Which components may be added",
  };
  if (!offered.length) {
    return (
      <p className="text-muted">
        {component
          ? "There is no component yet. Create one first."
          : "There is no type with entries yet. Create one first."}
      </p>
    );
  }
  return (
    <fieldset>
      <legend className="mb-1 font-medium">{words[kind]}</legend>
      {offered.map(({ key, name }) => (
        <CheckRow
          key={key}
          type={kind === "component" ? "radio" : "checkbox"}
          name="chosen"
          label={name}
          detail={key}
          checked={chosen.includes(key)}
          onChange={({ target }) =>
            setChosen(
              kind === "component"
                ? [key]
                : target.checked
                  ? [...chosen, key]
                  : chosen.filter((other) => other !== key),
            )
          }
        />
      ))}
    </fieldset>
  );
}

function ShapeProblem() {
  const problem = useProblem("shape");
  return problem ? (
    <p tabIndex={-1} className="text-sm text-danger">
      {problem}
    </p>
  ) : null;
}
function LocalizedProblem() {
  const problem = useProblem("localized");
  return problem ? <p className="text-sm text-danger">{problem}</p> : null;
}

/** `field` is empty for a new one. `onDone(type, name)` gets the type as it is now. */
export function FieldForm({ base, type, types, field, onDone, onCancel }) {
  const [kind, setKind] = useState(field?.shape.kind ?? "text");
  const shape = field?.shape ?? {};
  const [options, setOptions] = useState(() => (shape.options ?? []).map((option) => ({ ...option, id: option.key })));
  const [chosen, setChosen] = useState(
    shape.kinds ?? shape.types ?? shape.components ?? (shape.component ? [shape.component] : []),
  );
  const component = type.kind === "component";
  const mayHaveMany = ["choice", "media", "reference", "component"].includes(kind);

  return (
    <Form
      method={field ? "PATCH" : "POST"}
      path={field ? `${base}/fields/${field.id}` : `${base}/types/${type.id}/fields`}
      words={formWords("field")}
      explain={(error) => error.code === "too_many" && error.message}
      prepare={(values) => ({
        ...(!field && { key: values.key }),
        name: values.name,
        help: values.help,
        shape: {
          // Rules that this form does not show stay as they are.
          ...field?.shape,
          ...shapeOf(kind, values, { options, chosen }),
          ...(field && "many" in shape && { many: shape.many }),
        },
        required: values.required === "true",
        localized: values.localized === "true",
      })}
      onDone={(data, { name }) => onDone(data, name)}
      className="max-w-[560px] gap-6"
    >
      {!field && (
        <Select
          label="Kind"
          name="kind"
          value={kind}
          hint={KINDS[kind][1]}
          options={Object.entries(KINDS)
            .filter(([kind]) => !(component && kind === "slug"))
            .map(([kind, [name]]) => [kind, name])}
          onChange={({ target }) => {
            setKind(target.value);
            setChosen(target.value === "media" ? ["image"] : []);
          }}
        />
      )}
      {field ? (
        <FormField as={Field} label="Name" name="name" defaultValue={field.name} autoFocus />
      ) : (
        <NameAndKey what="field" />
      )}
      <FormField
        as={Field}
        label="Help for editors, optional"
        name="help"
        defaultValue={field?.help}
        hint="One sentence that stands above the field."
      />
      {["text", "long_text"].includes(kind) && (
        <FormField
          as={Field}
          label="Longest text, optional"
          name="longest"
          type="number"
          min={1}
          max={kind === "text" ? 1000 : 50000}
          hint={`In characters. Without a number it is ${kind === "text" ? "1000" : "50,000"}.`}
          defaultValue={shape.longest ?? ""}
          className="max-w-40"
        />
      )}
      {["number", "decimal"].includes(kind) && (
        <>
          {kind === "decimal" && (
            <FormField
              as={Field}
              label="Digits after the point"
              name="places"
              type="number"
              min={0}
              max={6}
              required
              hint="Two for most prices."
              defaultValue={shape.places ?? 2}
              className="max-w-40"
            />
          )}
          <div className="flex flex-wrap gap-5">
            <div className="w-40">
              <FormField
                as={Field}
                label="Least, optional"
                name="least"
                type="number"
                step="any"
                defaultValue={shape.least ?? ""}
              />
            </div>
            <div className="w-40">
              <FormField
                as={Field}
                label="Most, optional"
                name="most"
                type="number"
                step="any"
                defaultValue={shape.most ?? ""}
              />
            </div>
          </div>
          {kind === "number" && (
            <CheckRow name="whole" value="true" label="Whole numbers only" defaultChecked={shape.whole} />
          )}
        </>
      )}
      {kind === "choice" && <Options options={options} setOptions={setOptions} />}
      {kind === "media" && (
        <fieldset>
          <legend className="mb-1 font-medium">Which files may be chosen</legend>
          {Object.entries(MEDIA_KINDS).map(([key, [, name, formats]]) => (
            <CheckRow
              key={key}
              name="chosen"
              label={name}
              why={formats}
              checked={chosen.includes(key)}
              onChange={({ target }) =>
                setChosen(target.checked ? [...chosen, key] : chosen.filter((other) => other !== key))
              }
            />
          ))}
        </fieldset>
      )}
      {["reference", "component", "blocks"].includes(kind) && (
        <Chosen
          kind={kind}
          types={field && kind === "component" ? types.filter(({ key }) => key === shape.component) : types}
          chosen={chosen}
          setChosen={setChosen}
        />
      )}
      <ShapeProblem />
      <div>
        {!field && mayHaveMany && (
          <CheckRow
            name="many"
            value="true"
            label="More than one"
            why="An editor can choose several. This cannot be changed later."
          />
        )}
        <CheckRow
          name="required"
          value="true"
          label="Needed to publish"
          why="A draft can be saved without it."
          defaultChecked={field?.required}
        />
        {!component && (
          <CheckRow
            name="localized"
            value="true"
            label="Different in each language"
            why="Without this, the value of the main language counts for all."
            defaultChecked={field ? field.localized : false}
          />
        )}
        <LocalizedProblem />
      </div>
      <div className="flex flex-wrap gap-3">
        <SubmitButton working="Saving...">{field ? "Save field" : "Add field"}</SubmitButton>
        <Button onClick={onCancel}>Cancel</Button>
      </div>
    </Form>
  );
}
