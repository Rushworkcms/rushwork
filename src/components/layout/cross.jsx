import { cn } from "@/lib/cn";

/** The + where two guide lines cross. Place its center with `className`. */
export function Cross({ className }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "pointer-events-none absolute size-[11px] before:absolute before:top-0 before:left-[5px] before:h-[11px] before:w-px before:bg-control after:absolute after:top-[5px] after:left-0 after:h-px after:w-[11px] after:bg-control",
        className,
      )}
    />
  );
}
