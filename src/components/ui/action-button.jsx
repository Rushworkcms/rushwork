"use client";

import { useState } from "react";

import { Button } from "@/components/ui/button";
import { DotLoader } from "@/components/ui/dot-loader";
import { Note } from "@/components/ui/note";

/**
 * A button that does its work at once, without a form. It keeps its width and ignores further clicks.
 * `run` returns the text of a problem, which then stands above the button. Without one, it goes on waiting,
 * because another page is on its way.
 */
export function ActionButton({ run, working, className = "", children, ...props }) {
  const [pending, setPending] = useState(false);
  const [problem, setProblem] = useState(null);

  async function start() {
    if (pending) return;
    setPending(true);
    setProblem(null);
    const text = await run();
    if (!text) return;
    setPending(false);
    setProblem(text);
  }

  return (
    <div className="flex flex-col gap-3">
      {problem && (
        <Note role="alert" tone="danger">
          {problem}
        </Note>
      )}
      <Button aria-disabled={pending} onClick={start} className={`grid ${className}`} {...props}>
        <span className={`col-start-1 row-start-1 ${pending ? "invisible" : ""}`}>{children}</span>
        <span className={`col-start-1 row-start-1 inline-flex items-center gap-2 ${pending ? "" : "invisible"}`}>
          <DotLoader />
          {working}
        </span>
      </Button>
    </div>
  );
}
