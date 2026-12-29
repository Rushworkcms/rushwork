"use client";

import { Button } from "@/components/ui/button";
import { CopyButton } from "@/components/ui/copy-button";

export const SAVE_CODES = {
  title: "Save your recovery codes",
  text: "Rushwork shows them only now. Keep them where you keep important papers or in a password manager, not on the same phone.",
};

/** `wide` puts them in two columns where there is room. */
export function RecoveryCodes({ codes, wide = false, onSaved }) {
  return (
    <div className="flex flex-col gap-7">
      <ol className={`grid gap-x-8 gap-y-2.5 ${wide ? "lg:grid-cols-[repeat(2,max-content)]" : ""}`}>
        {codes.map((code, index) => (
          <li key={code} className="flex items-baseline gap-3">
            <span aria-hidden="true" className="w-5 text-right text-sm text-muted tabular-nums">
              {index + 1}
            </span>
            <span className="font-mono text-sm break-all">{code}</span>
          </li>
        ))}
      </ol>
      <div className="flex flex-wrap items-start gap-3">
        <CopyButton text={codes.join("\n")}>Copy all</CopyButton>
        <Button variant="primary" onClick={onSaved}>
          I saved them
        </Button>
      </div>
    </div>
  );
}
