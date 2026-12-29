import Link from "next/link";

import { cn } from "@/lib/cn";

export function TextLink({ className, ...props }) {
  return (
    <Link
      className={cn(
        "rounded-md underline decoration-control underline-offset-[3px] hover:decoration-foreground",
        className,
      )}
      {...props}
    />
  );
}
