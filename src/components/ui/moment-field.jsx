"use client";

import { Field } from "@/components/ui/field";
import { useReady } from "@/components/ui/when";

const two = (number) => String(number).padStart(2, "0");

/** The form that the browser's own field for a moment wants, in the time zone of the reader. */
function localMoment(iso) {
  if (!iso) return "";
  const at = new Date(iso);
  return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}T${two(at.getHours())}:${two(at.getMinutes())}`;
}

/** Shows and takes the reader's own time. `value` and `onChange` use UTC. */
export function MomentField({ value, onChange, disabled, ...props }) {
  const ready = useReady();
  return (
    <Field
      {...props}
      key={ready}
      type="datetime-local"
      readOnly={disabled}
      defaultValue={ready ? localMoment(value) : ""}
      onChange={({ target }) => onChange(target.value ? new Date(target.value).toISOString() : undefined)}
    />
  );
}
