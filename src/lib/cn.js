import { clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

const merge = extendTailwindMerge({ extend: { theme: { text: ["md"] } } });

export function cn(...classes) {
  return merge(clsx(classes));
}
