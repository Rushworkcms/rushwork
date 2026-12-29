"use client";

import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { moved, OrderedRows } from "@/components/ui/order";
import { TextLink } from "@/components/ui/text-link";
import { get } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

export const entryTitle = (entry) => entry?.title || "Without a title";

/** Finds entries by their title. Opens in place, and Escape closes it. */
function Picker({ base, id, label, types, wanted, without, onChoose, onClose }) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState(null);

  useEffect(() => {
    let current = true;
    const wait = setTimeout(
      async () => {
        const search = new URLSearchParams({ type: wanted.join(","), q: query });
        const { data, error } = await get(`${base}/entries?${search}`);
        if (current) setFound(error ? { problem: generalProblem(error).text } : data);
      },
      query ? 250 : 0,
    );
    return () => {
      current = false;
      clearTimeout(wait);
    };
  }, [base, query, wanted]);

  const entries = found?.entries?.filter((entry) => !without.includes(entry.id)) ?? [];
  return (
    <div
      role="group"
      aria-label={`Choose for ${label}`}
      onKeyDown={(event) => event.key === "Escape" && onClose()}
      className="flex flex-col gap-3 border-y py-4"
    >
      <Field
        label="Find by title"
        name={`${id}-search`}
        autoFocus
        value={query}
        onChange={({ target }) => setQuery(target.value)}
        side={
          <Button variant="ghost" size="compact" onClick={onClose}>
            Close
          </Button>
        }
      />
      <p role="status" className="text-sm text-muted">
        {!found
          ? "Searching..."
          : (found.problem ??
            (entries.length
              ? `${entries.length}${found.more ? " of more" : ""} found`
              : query
                ? "No entry has this in its title."
                : "There is no other entry to choose yet."))}
      </p>
      {entries.length > 0 && (
        <ul className="max-h-72 divide-y overflow-y-auto">
          {entries.map((entry) => (
            <li key={entry.id}>
              <button
                type="button"
                onClick={() => onChoose(entry)}
                className="flex min-h-11 w-full flex-wrap items-baseline justify-between gap-x-4 rounded-md px-2 py-2 text-left hover:bg-subtle"
              >
                <span className="min-w-0 font-medium wrap-anywhere">{entryTitle(entry)}</span>
                <span className="text-sm text-muted">{types[entry.type]?.name}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** One entry, or several in an order. The value is the ID, or a list of them. */
export function ReferenceField({ base, id, label, hint, side, problem, shape, types, value, disabled, onChange }) {
  const [open, setOpen] = useState(false);
  const [known, setKnown] = useState({});
  const opener = useRef(null);
  const ids = shape.many ? (value ?? []) : value ? [value] : [];
  const missing = ids.filter((one) => !(one in known)).join(",");

  useEffect(() => {
    if (!missing) return;
    let current = true;
    get(`${base}/entries?ids=${missing}`).then(({ data }) => {
      if (!current || !data) return;
      const read = Object.fromEntries(missing.split(",").map((one) => [one, null]));
      for (const entry of data.entries) read[entry.id] = entry;
      setKnown((before) => ({ ...before, ...read }));
    });
    return () => {
      current = false;
    };
  }, [base, missing]);

  function close() {
    setOpen(false);
    requestAnimationFrame(() => opener.current?.focus());
  }
  const change = (next) => onChange(shape.many ? (next.length ? next : undefined) : next[0]);
  const nameOf = (one) => (one in known ? (known[one] ? entryTitle(known[one]) : "A deleted entry") : "Loading...");

  return (
    <div role="group" aria-labelledby={`${id}-label`} className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <span id={`${id}-label`} className="font-medium">
          {label}
        </span>
        {side}
      </div>
      {hint && <p className="text-sm text-muted">{hint}</p>}
      {ids.length > 0 && (
        <OrderedRows
          label={label}
          disabled={disabled || !shape.many}
          onMove={(from, to) => change(moved(ids, from, to))}
          rows={ids.map((one) => ({
            id: one,
            name: nameOf(one),
            content: (
              <span className="block py-1 wrap-anywhere">
                {known[one] ? (
                  <TextLink href={`${base}/content/${one}`} target="_blank">
                    {nameOf(one)}
                  </TextLink>
                ) : (
                  <span className="text-muted">{nameOf(one)}</span>
                )}
                <span className="block text-sm text-muted">{types[known[one]?.type]?.name}</span>
              </span>
            ),
            actions: !disabled && (
              <Button
                variant="ghost"
                size="compact"
                aria-label={`Remove ${nameOf(one)}`}
                onClick={() => change(ids.filter((other) => other !== one))}
              >
                Remove
              </Button>
            ),
          }))}
        />
      )}
      {open ? (
        <Picker
          base={base}
          id={id}
          label={label}
          types={types}
          wanted={shape.types}
          without={ids}
          onClose={close}
          onChoose={(entry) => {
            setKnown((before) => ({ ...before, [entry.id]: entry }));
            change(shape.many ? [...ids, entry.id] : [entry.id]);
            close();
          }}
        />
      ) : (
        !disabled && (
          <Button id={id} ref={opener} size="compact" className="self-start" onClick={() => setOpen(true)}>
            {shape.many ? "Add entry" : ids.length ? "Choose another entry" : "Choose entry"}
          </Button>
        )
      )}
      {problem && (
        <p id={`${id}-problem`} className="text-sm text-danger">
          {problem}
        </p>
      )}
    </div>
  );
}
