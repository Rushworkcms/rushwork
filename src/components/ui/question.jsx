"use client";

import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { DotLoader } from "@/components/ui/dot-loader";
import { Note } from "@/components/ui/note";

/** The second click of a double click lands on whatever took the place of the opener. It answers nothing. */
const isSecondClick = (event) => event.detail > 1;

/**
 * Asks in place before something is taken away. Focus starts on Cancel, and Escape cancels.
 * `tone="primary"` is for a question that takes nothing away. `children` are fields that belong to the answer.
 * `onYes` does the work and returns the text of a problem, if there is one. The opener takes the focus back in `onNo`.
 */
export function Question({ title, text, yes, no = "Cancel", working, tone = "danger", onYes, onNo, children }) {
  const cancel = useRef(null);
  const [pending, setPending] = useState(false);
  const [problem, setProblem] = useState(null);

  useEffect(() => cancel.current?.focus(), []);

  async function confirm(event) {
    if (pending || isSecondClick(event)) return;
    setPending(true);
    const text = await onYes();
    // Without a problem, the answer has already closed this question or left the page.
    if (!text) return;
    setPending(false);
    setProblem(text);
  }

  return (
    <div
      role="group"
      aria-label={title}
      onKeyDown={(event) => event.key === "Escape" && !pending && onNo()}
      className="flex flex-wrap items-center justify-between gap-x-6 gap-y-4 whitespace-normal"
    >
      <div className="flex max-w-[560px] flex-col gap-1">
        <p className="font-medium">{title}</p>
        <p className="text-muted">{text}</p>
        {children && (
          // The problem was about the answer before this change.
          <div className="mt-3 max-w-[480px]" onChange={() => setProblem(null)}>
            {children}
          </div>
        )}
        {problem && (
          <Note role="alert" tone="danger" className="mt-2">
            {problem}
          </Note>
        )}
      </div>
      <div className="flex flex-wrap gap-3">
        <Button ref={cancel} aria-disabled={pending} onClick={(event) => !pending && !isSecondClick(event) && onNo()}>
          {no}
        </Button>
        <Button variant={tone} aria-disabled={pending} onClick={confirm}>
          {pending && <DotLoader />}
          {pending ? working : yes}
        </Button>
      </div>
    </div>
  );
}
