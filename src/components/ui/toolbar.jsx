"use client";

import { useRef } from "react";
import { useRouter } from "next/navigation";
import { CaretDownIcon, MagnifyingGlassIcon } from "@phosphor-icons/react";

import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";

/** The address of a list with other filters. Empty ones are left out. */
export const withFilters = (path, filters) => {
  const query = new URLSearchParams(Object.entries(filters).filter(([, value]) => value));
  return `${path}${query.size ? `?${query}` : ""}`;
};

/** Above a list. A choice counts at once, a search with Enter or the button. `at(values)` returns the new address. */
export function Toolbar({ at, children }) {
  const router = useRouter();
  const form = useRef(null);
  const go = () =>
    router.push(at(Object.fromEntries([...new FormData(form.current)].map(([name, value]) => [name, value.trim()]))));
  return (
    <form
      ref={form}
      role="search"
      onSubmit={(event) => {
        event.preventDefault();
        go();
      }}
      onChange={({ target }) => target.tagName === "SELECT" && go()}
      className="flex flex-wrap gap-3 px-edge pb-5"
    >
      {children}
      <Button type="submit" size="compact">
        Search
      </Button>
    </form>
  );
}

/** `options` are `[value, name]`. */
export function Filter({ label, name, value, options }) {
  return (
    <div className="relative">
      <select
        name={name}
        aria-label={label}
        defaultValue={value ?? ""}
        className="h-9 appearance-none rounded-md bg-subtle pr-8 pl-3 font-medium max-md:h-11 max-md:text-lg pointer-coarse:h-11"
      >
        {options.map(([option, text]) => (
          <option key={option} value={option}>
            {text}
          </option>
        ))}
      </select>
      <CaretDownIcon
        size={14}
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-muted"
      />
    </div>
  );
}

export function SearchField({ label, className, inputClassName, ...props }) {
  return (
    <div className={cn("relative min-w-40 flex-1 sm:max-w-80", className)}>
      <MagnifyingGlassIcon
        size={16}
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-muted"
      />
      <input
        type="search"
        aria-label={label}
        placeholder={label}
        autoComplete="off"
        className={cn(
          "h-9 w-full rounded-md border border-transparent bg-subtle pr-3 pl-9 outline-none placeholder:text-muted focus:border-control focus-visible:outline-none max-md:h-11 max-md:text-lg pointer-coarse:h-11",
          inputClassName,
        )}
        {...props}
      />
    </div>
  );
}
