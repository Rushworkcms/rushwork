"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";

import { Button } from "@/components/ui/button";
import { LinkButton } from "@/components/ui/link-button";
import { PLACES, rememberEnvironment } from "@/lib/environments";

/** The rows of the chosen environment, and how many each of the others has, as `[kind, count]`. */
export function split(rows, environment) {
  const of = (kind) => rows.filter((row) => row.environment === kind);
  const others = Object.keys(PLACES).filter((kind) => kind !== environment);
  return [of(environment), others.map((kind) => [kind, of(kind).length]).filter(([, count]) => count > 0)];
}

/** Below a list: which environment it shows, and the way to the rows of the others. `words(count, kind)` is one link. */
export function OtherEnvironments({ base, environment, others, words, children }) {
  const router = useRouter();
  return (
    <p role="status" className="px-edge py-4 text-sm text-muted">
      {PLACES[environment]} only.{" "}
      {others.map(([kind, count]) => (
        <span key={kind}>
          <LinkButton
            onClick={() => {
              rememberEnvironment(base, kind);
              router.refresh();
              // This button is gone after that.
              document.getElementById("content")?.focus({ preventScroll: true });
            }}
          >
            {words(count, kind)}
          </LinkButton>{" "}
        </span>
      ))}
      {children}
    </p>
  );
}

/** Leads to a list or a form, and shows it for one environment. */
export const ToEnvironment = ({ base, kind, href, variant, label, children }) => (
  <Button asChild variant={variant}>
    <Link href={href} aria-label={label} onClick={() => rememberEnvironment(base, kind)}>
      {children}
    </Link>
  </Button>
);
