import { useEffect, useState } from "react";

import { useSide } from "@/components/layout/beside";

// Kept in memory only, so it is gone after a reload.
let waiting = null;

/** Leaves one sentence for the page that opens next. */
export const leaveNews = (text) => {
  waiting = text;
};

/** `[news, setNews]`. Starts with what the page before left, or with `first`. A list beside its details leaves the news to them. */
export function useNews(first = null) {
  const list = useSide() === "list";
  const state = useState(() => (typeof window === "undefined" || list ? first : (waiting ?? first)));
  useEffect(() => leaveNews(null), []);
  return state;
}
