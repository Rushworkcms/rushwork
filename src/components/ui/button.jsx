import { cva } from "class-variance-authority";
import { Slot } from "radix-ui";

import { cn } from "@/lib/cn";

const styles = cva(
  "inline-flex items-center justify-center gap-2 rounded-md font-medium whitespace-nowrap transition-colors duration-[120ms] select-none aria-disabled:cursor-default",
  {
    variants: {
      variant: {
        primary: "bg-foreground text-background hover:bg-muted",
        secondary: "bg-subtle hover:bg-selected",
        danger: "bg-subtle text-danger hover:bg-selected",
        ghost: "text-muted hover:bg-subtle hover:text-foreground",
      },
      size: {
        default: "h-11 px-4",
        compact: "h-9 px-3 text-sm max-md:h-11 pointer-coarse:h-11",
        icon: "size-9 max-md:size-11 pointer-coarse:size-11",
      },
    },
    defaultVariants: { variant: "secondary", size: "default" },
  },
);

export function Button({ asChild = false, variant, size, className, ...props }) {
  const Component = asChild ? Slot.Root : "button";
  return (
    <Component type={asChild ? undefined : "button"} className={cn(styles({ variant, size }), className)} {...props} />
  );
}
