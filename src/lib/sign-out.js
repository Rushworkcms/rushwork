import { useState } from "react";

import { send } from "@/lib/api-client";

/** Returns `[state, signOut]`. The state is "ready", "leaving" or "failed". */
export function useSignOut() {
  const [state, setState] = useState("ready");
  async function signOut() {
    if (state === "leaving") return;
    setState("leaving");
    const { error } = await send("POST", "/auth/logout");
    if (error) return setState("failed");
    // A full load, so nothing of this account stays in the memory of the page.
    window.location.replace("/sign-in");
  }
  return [state, signOut];
}
