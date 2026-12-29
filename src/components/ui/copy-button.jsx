"use client";

import { useState } from "react";
import { CheckIcon, CopyIcon } from "@phosphor-icons/react";

import { Button } from "@/components/ui/button";

const WORDS = { copied: "Copied", failed: "Copying did not work. Select the text and copy it yourself." };

export function CopyButton({ text, children, ...props }) {
  const [state, setState] = useState("ready");

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setState("copied");
    } catch {
      setState("failed");
    }
  }

  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
      <Button onClick={copy} {...props}>
        {state === "copied" ? <CheckIcon size={16} aria-hidden="true" /> : <CopyIcon size={16} aria-hidden="true" />}
        {state === "copied" ? "Copied" : children}
      </Button>
      <span role="status" className={state === "failed" ? "text-sm text-muted" : "sr-only"}>
        {WORDS[state]}
      </span>
    </div>
  );
}
