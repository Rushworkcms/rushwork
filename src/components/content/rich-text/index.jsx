"use client";

import { useEffect, useState } from "react";
import { XCircleIcon } from "@phosphor-icons/react";

import { ShowText } from "@/components/content/rich-text/show-text";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";
import { blockName, blocksOf } from "@/lib/rich-text";
import { problemText } from "@/lib/shapes";

/**
 * A formatted text. It is drawn at once, so it can be read before the editor is there.
 * Editor.js needs a browser and is larger than the rest of the form, so it comes after the page.
 * `startWith` is `{ name, take(path) }` for a translation that can begin with the blocks of the main language.
 */
export function RichText({
  id,
  label,
  hint,
  side,
  problems = [],
  disabled,
  base,
  mayUpload,
  shape,
  value,
  onChange,
  startWith,
}) {
  const [Editor, setEditor] = useState(null);
  const [state, setState] = useState("loading");
  const [tries, setTries] = useState(0);
  useEffect(() => {
    if (disabled) return;
    let current = true;
    import("@/components/content/rich-text/editor").then(
      (module) => current && setEditor(() => module.default),
      () => current && setState("failed"),
    );
    return () => {
      current = false;
    };
  }, [disabled, tries]);

  const writing = !disabled && state === "ready";
  const own = problems.find(({ path }) => path === id);
  const blocks = blocksOf(value);
  const wrong = problems
    .map(({ path }) => blocks.findIndex((block) => path.startsWith(`${id}/${block.id}`)))
    .filter((place) => place >= 0);
  const problem = own
    ? problemText(own)
    : wrong.length > 0 && `Block ${wrong[0] + 1}, ${blockName(blocks[wrong[0]])}, needs fixing.`;

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <span id={`${id}-label`} className="font-medium">
          {label}
        </span>
        {side}
      </div>
      {hint && (
        <p id={`${id}-hint`} className="text-sm text-muted">
          {hint}
        </p>
      )}
      <div
        id={id}
        role="group"
        tabIndex={-1}
        aria-labelledby={`${id}-label`}
        aria-describedby={[hint && `${id}-hint`, problem && `${id}-problem`].filter(Boolean).join(" ") || undefined}
        aria-busy={!disabled && state === "loading" ? true : undefined}
        className={cn(
          "@container/writing rounded-md border border-transparent bg-subtle",
          writing && "focus-within:border-control",
          problem && "border-danger",
        )}
      >
        {!writing && (
          <div className="rt-area rt-reading">
            <ShowText base={base} value={value} />
          </div>
        )}
        {!disabled && Editor && state !== "failed" && (
          <div className={writing ? undefined : "hidden"}>
            <Editor
              key={`${tries} ${JSON.stringify([shape.blocks, shape.largest_heading])}`}
              {...{ id, label, shape, base, mayUpload, value, problems, onChange }}
              onReady={() => setState("ready")}
              onFailed={() => setState("failed")}
            />
          </div>
        )}
        {!disabled && state === "loading" && (
          <p role="status" className="px-5 pb-3 text-sm text-muted">
            Loading the editor. You can already read the text.
          </p>
        )}
      </div>
      {writing && startWith && !blocks.length && (
        <Button size="compact" className="self-start" onClick={() => startWith.take([id])}>
          Start with the {startWith.name} blocks
        </Button>
      )}
      {!disabled && state === "failed" && (
        <div role="alert" className="flex flex-col items-start gap-2 text-sm">
          <p className="flex items-start gap-1.5">
            <XCircleIcon size={16} aria-hidden="true" className="mt-0.5 shrink-0 text-danger" />
            The editor could not be loaded, so {label} can only be read. The other fields can be changed and saved.
          </p>
          <Button
            size="compact"
            onClick={() => {
              setState("loading");
              setTries(tries + 1);
            }}
          >
            Try again
          </Button>
        </div>
      )}
      {problem && (
        <p id={`${id}-problem`} className="flex items-start gap-1.5 text-sm">
          <XCircleIcon size={16} aria-hidden="true" className="mt-0.5 shrink-0 text-danger" />
          {problem}
        </p>
      )}
    </div>
  );
}
