"use client";

import { useEffect, useRef } from "react";

/** `arrived` is for a step that replaces a form: focus moves here, so a screen reader reads what happened. */
export function Title({ children, text, arrived = false }) {
  const heading = useRef(null);
  useEffect(() => {
    if (arrived) heading.current?.focus();
  }, [arrived]);
  return (
    <div className="flex flex-col gap-2">
      <h1 ref={heading} tabIndex={-1} className="text-2xl leading-[1.2] font-semibold tracking-[-0.01em] outline-none">
        {children}
      </h1>
      {text && <p className="text-muted">{text}</p>}
    </div>
  );
}
