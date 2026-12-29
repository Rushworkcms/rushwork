import { useEffect, useState } from "react";

// Kept in memory only, so it is gone after a reload.
let waiting = null;

/** Leaves one sentence for the page that opens next. */
export const leaveNews = (text) => {
  waiting = text;
};

/** `[news, setNews]`. Starts with what the page before left, or with `first`. */
export function useNews(first = null) {
  const state = useState(() => (typeof window === "undefined" ? first : (waiting ?? first)));
  useEffect(() => leaveNews(null), []);
  return state;
}
