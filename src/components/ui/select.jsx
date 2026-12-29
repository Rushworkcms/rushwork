"use client";

import { CaretDownIcon } from "@phosphor-icons/react";

import { useProblem } from "@/components/ui/form";

/** The list of the browser itself. It works with every keyboard, screen reader and phone. `options` are `[value, name]`. */
export function Select({ label, name, options, hint, side, problem: given, ...props }) {
  const own = useProblem(name);
  const problem = given ?? own;
  return (
    <div className="flex w-full flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <label htmlFor={name} className="font-medium">
          {label}
        </label>
        {side}
      </div>
      {hint && (
        <p id={`${name}-hint`} className="text-sm text-muted">
          {hint}
        </p>
      )}
      <div className="relative">
        <select
          id={name}
          name={name}
          aria-invalid={problem ? true : undefined}
          aria-describedby={
            [hint && `${name}-hint`, problem && `${name}-problem`].filter(Boolean).join(" ") || undefined
          }
          className="h-11 w-full appearance-none rounded-md border border-transparent bg-subtle pr-9 pl-3 outline-none focus:border-control focus-visible:outline-none max-md:text-lg"
          {...props}
        >
          {options.map(([value, text]) => (
            <option key={value} value={value}>
              {text}
            </option>
          ))}
        </select>
        <CaretDownIcon
          size={14}
          className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-muted"
          aria-hidden="true"
        />
      </div>
      {problem && (
        <p id={`${name}-problem`} className="text-sm">
          {problem}
        </p>
      )}
    </div>
  );
}
