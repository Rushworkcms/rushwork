"use client";

import { useEffect, useRef, useState } from "react";

import { CopyButton } from "@/components/ui/copy-button";
import { DotLoader } from "@/components/ui/dot-loader";
import { send } from "@/lib/api-client";

/**
 * Asks for a new authenticator secret when the page opens. Returns `{ app, problem, again }`.
 * The secret lives in this page only, and the server never gives it out a second time.
 */
export function useNewApp() {
  const [state, setState] = useState({});
  const asked = useRef(false);

  async function ask() {
    const { data, error } = await send("POST", "/auth/mfa/totp/setup");
    setState(error ? { problem: error } : { app: data });
  }
  useEffect(() => {
    // Every request makes the secret of the one before useless, so it must be asked once.
    if (asked.current) return;
    asked.current = true;
    ask();
  }, []);

  function again() {
    setState({});
    ask();
  }
  return { ...state, again };
}

/** The QR code and the same secret as text. Dark on white in both themes, because phones read it best that way. */
export function NewAppSecret({ app }) {
  if (!app) {
    return (
      <div
        role="status"
        className="flex size-[168px] items-center justify-center gap-2 rounded-md bg-subtle text-muted"
      >
        <DotLoader />
        Loading...
      </div>
    );
  }
  const size = app.picture_size + 8;
  return (
    <div className="flex flex-col gap-4">
      <svg
        role="img"
        aria-label="QR code for your authenticator app"
        viewBox={`-4 -4 ${size} ${size}`}
        shapeRendering="crispEdges"
        className="size-[200px] rounded-md"
      >
        <rect x="-4" y="-4" width={size} height={size} fill="#ffffff" />
        <path d={app.picture} fill="#000000" />
      </svg>
      <div className="flex flex-col items-start gap-2">
        <p className="font-medium">Key</p>
        <p className="font-mono text-sm break-words select-all">{app.key}</p>
        <CopyButton text={app.key.replaceAll(" ", "")}>Copy key</CopyButton>
      </div>
    </div>
  );
}
