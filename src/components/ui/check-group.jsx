"use client";

import { CheckRow } from "@/components/ui/check-row";
import { useProblem } from "@/components/ui/form";

/** Checkboxes with one name. `options` are the props of each `CheckRow`. Read them with `checkedValues(name)`. */
export function CheckGroup({ label, name, options, chosen = [] }) {
  const problem = useProblem(name);
  return (
    <fieldset aria-describedby={problem ? `${name}-problem` : undefined}>
      <legend className="sr-only">{label}</legend>
      {problem && (
        <p id={`${name}-problem`} className="pb-2 text-sm text-danger">
          {problem}
        </p>
      )}
      {options.map((option) => (
        <CheckRow key={option.value} name={name} defaultChecked={chosen.includes(option.value)} {...option} />
      ))}
    </fieldset>
  );
}

/** FormData keeps every value, but the form sends one for each name. */
export const checkedValues = (name) =>
  [...document.querySelectorAll(`input[name="${name}"]:checked`)].map(({ value }) => value);
