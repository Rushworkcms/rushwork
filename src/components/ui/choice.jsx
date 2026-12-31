"use client";

import { useState } from "react";

import { cn } from "@/lib/cn";

/**
 * One of a few, all visible. Real radio buttons, so arrow keys and forms work without extra code.
 * `options` are `[value, name, hint]`. The hint of the chosen one stands below.
 * `size="compact"` is for a bar above a list. It starts with `defaultValue`, or with the first one when that is not offered.
 */
export function Choice({ label, hideLabel, name, options, defaultValue, size, onChange }) {
  const [value, setValue] = useState((options.find(([option]) => option === defaultValue) ?? options[0])[0]);
  const hint = options.find(([option]) => option === value)?.[2];
  return (
    <fieldset className="flex min-w-0 flex-col items-start gap-2">
      <legend className={hideLabel ? "sr-only" : "mb-2 font-medium"}>{label}</legend>
      <div className={cn("flex max-w-full flex-wrap gap-1 rounded-md bg-subtle p-1", size === "compact" && "p-[3px]")}>
        {options.map(([option, text]) => (
          <label
            key={option}
            className={cn(
              "relative grid cursor-pointer place-items-center rounded-md px-3 font-medium text-muted transition-colors duration-[120ms] hover:text-foreground has-checked:bg-selected has-checked:text-foreground has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-control max-md:min-h-11 pointer-coarse:min-h-11",
              size === "compact" ? "min-h-7.5 text-sm" : "min-h-9",
            )}
          >
            <input
              type="radio"
              name={name}
              value={option}
              checked={option === value}
              onChange={() => {
                setValue(option);
                onChange?.(option);
              }}
              className="absolute inset-0 cursor-pointer appearance-none rounded-md outline-none"
            />
            <span className="pointer-events-none relative">{text}</span>
          </label>
        ))}
      </div>
      {hint && (
        <p aria-live="polite" className="max-w-[560px] text-sm text-muted">
          {hint}
        </p>
      )}
    </fieldset>
  );
}
