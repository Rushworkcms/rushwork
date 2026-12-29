import { useEffect, useState } from "react";

// The token of a link that was pasted into this tab. Next.js writes the address of the page before once more, a moment
// after it changed, and that can remove a token that has just arrived.
let pasted = "";

/** The token of an email link stands after the # sign, which browsers never send to a server. */
export const linkToken = () => window.location.hash.slice(1) || pasted;

/** Takes a used token out of the address bar and the history. */
export function forgetLinkToken() {
  pasted = "";
  window.history.replaceState(null, "", window.location.pathname);
}

/**
 * Where a page that was opened by an email link stands: "form", "done" or "expired".
 * A newer link pasted into the same tab changes only the part after the # sign, so the page does not load again.
 * This starts it over.
 */
export function useLinkState() {
  const [state, setState] = useState("form");
  useEffect(() => {
    const startOver = ({ newURL }) => {
      pasted = new URL(newURL).hash.slice(1);
      setState("form");
    };
    window.addEventListener("hashchange", startOver);
    return () => window.removeEventListener("hashchange", startOver);
  }, []);
  return [state, setState];
}
