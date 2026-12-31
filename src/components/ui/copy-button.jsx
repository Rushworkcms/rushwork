"use client";

import { useState } from "react";
import { CheckIcon, CopyIcon } from "@phosphor-icons/react";

import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";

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

  const copied = state === "copied";
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
      <Button onClick={copy} {...props}>
        {copied ? <CheckIcon size={16} aria-hidden="true" /> : <CopyIcon size={16} aria-hidden="true" />}
        {/* Both words lie in one place, so the button keeps its width and nothing beside it moves. */}
        <span className="grid justify-items-center *:col-start-1 *:row-start-1">
          <span className={cn(copied && "invisible")}>{children}</span>
          <span className={cn(!copied && "invisible")}>Copied</span>
        </span>
      </Button>
      <span role="status" className={state === "failed" ? "text-sm text-muted" : "sr-only"}>
        {WORDS[state]}
      </span>
    </div>
  );
}
