"use client";

import { createContext, useContext, useState } from "react";
import { EyeSlashIcon } from "@phosphor-icons/react";

import { MediaField } from "@/components/content/media-field";
import { ReferenceField } from "@/components/content/reference";
import { RichText } from "@/components/content/rich-text";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Field } from "@/components/ui/field";
import { MomentField } from "@/components/ui/moment-field";
import { moved, OrderedRows } from "@/components/ui/order";
import { Select } from "@/components/ui/select";
import { TextArea } from "@/components/ui/text-area";
import { cn } from "@/lib/cn";
import { addressOf, newKey, summary, valueOf } from "@/lib/document";
import { active, problemText, unfitText } from "@/lib/shapes";
import { inSections, isShown, startValues } from "@/lib/types";

/**
 * `{ base, types, problems, disabled, mayUpload, change(path, value), enter(path) }` for every field below.
 * `kept` are values from before a field changed its kind. `trying` is the form of a type that is being built. Nothing in it is saved.
 */
export const Editing = createContext(null);

/** Several boxes, or a list of blocks, with one name above. */
function Group({ id, label, hint, side, problem, children }) {
  return (
    <div role="group" aria-labelledby={`${id}-label`} className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <span id={`${id}-label`} className="font-medium">
          {label}
        </span>
        {side}
      </div>
      {hint && <p className="text-sm text-muted">{hint}</p>}
      {children}
      {problem && (
        <p id={`${id}-problem`} className="text-sm text-danger">
          {problem}
        </p>
      )}
    </div>
  );
}

function Blocks({ id, path, shape, value, nested, ...group }) {
  const { types, disabled, change, enter, opened, setOpened, problems } = useContext(Editing);
  const [removed, setRemoved] = useState(null);
  const blocks = value ?? [];
  const allowed = shape.kind === "blocks" ? shape.components : [shape.component];
  const save = (next) => change(path, next.length ? next : undefined);

  function open(key) {
    if (nested) return enter([...path, key]);
    setOpened(opened === `${id}/${key}` ? null : `${id}/${key}`);
  }
  function add(type) {
    const key = newKey();
    setRemoved(null);
    save([...blocks, { ...startValues(types[type]), _type: type, _key: key }]);
    open(key);
  }

  return (
    <Group id={id} {...group}>
      {blocks.length > 0 && (
        <OrderedRows
          label={group.label}
          disabled={disabled}
          onMove={(from, to) => save(moved(blocks, from, to))}
          rows={blocks.map((block, place) => {
            const type = types[block._type];
            const key = block._key;
            const here = `${id}/${key}`;
            const shown = !nested && opened === here;
            const name = `${type?.name ?? block._type} ${place + 1}`;
            const wrong = problems.some(({ path }) => path === here || path.startsWith(`${here}/`));
            return {
              id: key,
              name,
              content: (
                <span className="block py-1">
                  <span className="block font-medium">{type?.name ?? block._type}</span>
                  <span className="line-clamp-1 text-sm wrap-anywhere text-muted">
                    {wrong ? <span className="text-danger">Something here needs fixing</span> : summary(type, block)}
                  </span>
                </span>
              ),
              actions: (
                <>
                  <Button
                    size="compact"
                    aria-label={`${shown ? "Close" : "Open"} ${name}`}
                    aria-expanded={nested ? undefined : shown}
                    onClick={() => open(key)}
                  >
                    {shown ? "Close" : "Open"}
                  </Button>
                  {!disabled && (
                    <Button
                      variant="ghost"
                      size="compact"
                      aria-label={`Remove ${name}`}
                      onClick={() => {
                        setRemoved({ name, place, block });
                        save(blocks.filter((other) => other._key !== key));
                      }}
                    >
                      Remove
                    </Button>
                  )}
                </>
              ),
              below: shown && (
                <div className="border-t py-5">
                  <Fields type={type} path={[...path, key]} value={block} nested />
                </div>
              ),
            };
          })}
        />
      )}
      {removed && (
        <p role="status" className="flex flex-wrap items-center gap-3 text-sm">
          {removed.name} is removed.
          <Button
            size="compact"
            onClick={() => {
              save([...blocks.slice(0, removed.place), removed.block, ...blocks.slice(removed.place)]);
              setRemoved(null);
            }}
          >
            Put it back
          </Button>
        </p>
      )}
      {!disabled && (
        <div className="flex flex-wrap gap-2 pt-1">
          {allowed.map((key, index) => (
            <Button key={key} id={index ? undefined : id} size="compact" onClick={() => add(key)}>
              Add {(types[key]?.name ?? key).toLowerCase()}
            </Button>
          ))}
        </div>
      )}
      {disabled && !blocks.length && <p className="text-muted">Empty</p>}
    </Group>
  );
}

/** Holds the text as it was typed, because half a document is no JSON yet. */
function JsonField({ id, value, disabled, onChange, problem, ...common }) {
  const written = (value) => (value === undefined ? "" : JSON.stringify(value, null, 2));
  const [text, setText] = useState(() => written(value));
  const [known, setKnown] = useState(value);
  const [wrong, setWrong] = useState(null);
  // The value changed from outside: it was saved, or a newer one was loaded.
  if (value !== known) {
    setKnown(value);
    setText(written(value));
    setWrong(null);
  }
  function type(next) {
    setText(next);
    try {
      const read = next.trim() ? JSON.parse(next) : undefined;
      setKnown(read);
      setWrong(null);
      onChange(read);
    } catch {
      setWrong("This is not finished JSON. The last version that was fine stays.");
    }
  }
  return (
    <TextArea
      {...common}
      id={id}
      rows={8}
      spellCheck={false}
      readOnly={disabled}
      value={text}
      problem={wrong ?? problem}
      onChange={({ target }) => type(target.value)}
    />
  );
}

/** For a value that its field cannot read any more. The input is empty, so this is the only place that shows it. */
const keptText = ({ value, ...problem }) =>
  `The earlier value${value ? ` ${value}` : ""} ${unfitText(problem)}. Rushwork keeps it, but websites get nothing here until there is a new value.`;

/** The input for one field. `path` is its place in the document. */
export function FieldInput({ field, path, value, nested, siblings = {} }) {
  const {
    base,
    types,
    disabled,
    mayUpload,
    change,
    enter,
    problems,
    kept = [],
    trying,
    startWith,
  } = useContext(Editing);
  const { shape, name: label, help, required, settings = {} } = field;
  const id = path.join("/");
  const found = problems.find(({ path }) => path === id);
  const old = value === undefined && kept.find(({ path }) => path === id);
  const problem = found ? problemText(found, field.shape.kind) : old ? keptText(old) : undefined;
  const onChange = (next) => change(path, next);
  const side = (required || settings.private) && (
    <span className="flex flex-wrap justify-end gap-x-3 text-sm text-muted">
      {required && <span>Needed to publish</span>}
      {settings.private && (
        <span className="flex items-center gap-1.5">
          <EyeSlashIcon size={16} aria-hidden="true" />
          Private, never on websites
        </span>
      )}
    </span>
  );
  const common = { label, hint: help || undefined, side, problem };
  const input = { ...common, name: id, readOnly: disabled };
  const text = {
    ...input,
    value: value ?? "",
    placeholder: settings.placeholder,
    onChange: ({ target }) => onChange(target.value || undefined),
  };
  const unit = settings.unit && {
    label: (
      <>
        {label}
        <span className="sr-only">, in {settings.unit}</span>
      </>
    ),
    children: (
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-y-0 left-0 flex w-full max-w-60 items-center justify-end pr-3.5 text-muted"
      >
        {settings.unit}
      </span>
    ),
  };
  // The unit stands inside of the input, so what is typed must end before it.
  const numeric = cn("max-w-60", settings.unit && (settings.unit.length > 6 ? "pr-40" : "pr-19"));
  const only = trying && ["media", "reference"].includes(shape.kind);
  if (only) {
    return (
      <Group {...common} id={id}>
        <p className="text-muted">Can be chosen in an entry, not in this preview.</p>
      </Group>
    );
  }

  switch (shape.kind) {
    case "text":
      return <Field {...text} maxLength={shape.longest ?? 1000} />;
    case "long_text":
      return (
        <TextArea
          {...common}
          id={id}
          readOnly={disabled}
          placeholder={settings.placeholder}
          value={value ?? ""}
          onChange={text.onChange}
        />
      );
    case "rich_text":
      return (
        <RichText
          {...common}
          id={id}
          problems={problems.filter(({ path }) => path === id || path.startsWith(`${id}/`))}
          base={base}
          shape={shape}
          mayUpload={mayUpload}
          value={value}
          disabled={disabled}
          onChange={onChange}
          startWith={path.length === 1 && field.localized && startWith ? startWith : undefined}
        />
      );
    case "slug": {
      const from = siblings.title;
      const made = from && addressOf(from);
      return (
        <Field
          {...text}
          spellCheck={false}
          autoCapitalize="none"
          side={
            !disabled && made && made !== value ? (
              <button
                type="button"
                onClick={() => onChange(made)}
                className="rounded-md text-sm underline decoration-control underline-offset-[3px] hover:decoration-foreground"
              >
                Make it from the title
              </button>
            ) : (
              side
            )
          }
        />
      );
    }
    case "number":
      return (
        <Field
          {...input}
          {...unit}
          type="number"
          step={shape.whole ? 1 : "any"}
          min={shape.least ?? undefined}
          max={shape.most ?? undefined}
          defaultValue={value ?? undefined}
          placeholder={settings.placeholder}
          className={numeric}
          onChange={({ target }) => onChange(Number.isNaN(target.valueAsNumber) ? undefined : target.valueAsNumber)}
        />
      );
    case "decimal":
      return <Field {...text} {...unit} inputMode="decimal" className={numeric} />;
    case "email":
      return <Field {...text} type="email" spellCheck={false} autoCapitalize="none" />;
    case "json":
      return <JsonField {...common} id={id} value={value} disabled={disabled} onChange={onChange} />;
    case "yes_no":
      return (
        <div>
          <CheckRow
            id={id}
            label={label}
            why={[help, settings.private && "Private, never on websites."].filter(Boolean).join(" ")}
            checked={value ?? false}
            disabled={disabled}
            onChange={({ target }) => onChange(target.checked)}
          />
          {problem && <p className="text-sm text-danger">{problem}</p>}
        </div>
      );
    case "date":
      return <Field {...text} type="date" className="max-w-60" />;
    case "date_time":
      return (
        <MomentField
          {...common}
          name={id}
          value={value}
          disabled={disabled}
          onChange={onChange}
          className="max-w-60"
          hint={help || "In your own time zone."}
        />
      );
    case "choice":
      if (shape.many) {
        const chosen = value ?? [];
        return (
          <Group {...common} id={id}>
            {shape.options.map(({ key, name }, index) => (
              <CheckRow
                key={key}
                id={index ? undefined : id}
                label={name}
                checked={chosen.includes(key)}
                disabled={disabled}
                onChange={({ target }) => {
                  const next = shape.options
                    .map((option) => option.key)
                    .filter((option) => (option === key ? target.checked : chosen.includes(option)));
                  onChange(next.length ? next : undefined);
                }}
              />
            ))}
          </Group>
        );
      }
      return (
        <Select
          {...common}
          name={id}
          value={value ?? ""}
          disabled={disabled}
          onChange={({ target }) => onChange(target.value || undefined)}
          options={[
            ["", "Not chosen"],
            ...shape.options.map(({ key, name }) => [key, name]),
            ...(value && !shape.options.some(({ key }) => key === value)
              ? [[value, `${value}, no longer offered`]]
              : []),
          ]}
        />
      );
    case "link":
      return (
        <Field
          {...text}
          inputMode="url"
          spellCheck={false}
          autoCapitalize="none"
          placeholder={settings.placeholder ?? "https://"}
        />
      );
    case "media":
      return (
        <MediaField
          {...common}
          base={base}
          id={id}
          shape={shape}
          value={value}
          disabled={disabled}
          mayUpload={mayUpload}
          onChange={onChange}
        />
      );
    case "reference":
      return (
        <ReferenceField
          {...common}
          base={base}
          id={id}
          shape={shape}
          types={types}
          value={value}
          disabled={disabled}
          onChange={onChange}
        />
      );
    case "component": {
      if (shape.many) return <Blocks {...common} id={id} path={path} shape={shape} value={value} nested={nested} />;
      const type = types[shape.component];
      return (
        <Group {...common} id={id}>
          {nested ? (
            <div className="flex flex-wrap items-center justify-between gap-3 border-y py-2">
              <span className="line-clamp-1 min-w-0 flex-1 text-muted">{summary(type, value) || "Empty"}</span>
              <Button id={id} size="compact" aria-label={`Open ${label}`} onClick={() => enter(path)}>
                Open
              </Button>
            </div>
          ) : (
            <div className="border-y py-5">
              <Fields type={type} path={path} value={value} nested />
            </div>
          )}
        </Group>
      );
    }
    case "blocks":
      return <Blocks {...common} id={id} path={path} shape={shape} value={value} nested={nested} />;
    default:
      return (
        <p className="text-muted">
          {label}: this page is older than the server and cannot show this kind of field. Reload it.
        </p>
      );
  }
}

/** The fields of one type. `nested` ones open deeper blocks in place of the whole column. */
export function Fields({ type, path, value, nested = false, only = () => true }) {
  const all = (type?.fields ?? []).filter(active);
  const title = all.find(({ shape }) => shape.kind === "text");
  const fields = all.filter((field) => only(field) && isShown(field, all, value));
  if (!all.length) return <p className="text-muted">This type has no fields yet.</p>;
  return (
    <div className="@container flex flex-col gap-8">
      {inSections(fields).map(({ section, fields }) => {
        const inputs = (
          <div className="grid gap-x-4 gap-y-7 @min-[480px]:grid-cols-2">
            {fields.map((field) => (
              <div
                key={field.id ?? field.uid}
                className={cn("min-w-0", field.settings?.width !== "half" && "@min-[480px]:col-span-2")}
              >
                <FieldInput
                  field={field}
                  path={[...path, field.key]}
                  value={valueOf(value, field.key)}
                  nested={nested}
                  siblings={{ title: title && valueOf(value, title.key) }}
                />
              </div>
            ))}
          </div>
        );
        if (section === null) return <div key="first">{inputs}</div>;
        return (
          <fieldset key={section} className="min-w-0">
            <legend className="mb-4 text-lg font-medium">{section || "Other fields"}</legend>
            {inputs}
          </fieldset>
        );
      })}
    </div>
  );
}
