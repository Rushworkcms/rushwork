"use client";

import { useSyncExternalStore } from "react";

import { dayWords, moment } from "@/lib/dates";

const never = () => () => {};

/** False on the server and until the page is ready, for what depends on the reader's own time zone. */
export const useReady = () =>
  useSyncExternalStore(
    never,
    () => true,
    () => false,
  );

/**
 * A moment in words. The server does not know the reader's time zone, so it writes UTC until the page is ready.
 * `inside` is for the middle of a sentence: "Published just now".
 */
export function When({ at, inside = false }) {
  const ready = useReady();
  const date = new Date(at);
  const full = `${date.toLocaleString("en-GB", { dateStyle: "long", timeStyle: "short", timeZone: "UTC" })} UTC`;
  const words = ready ? moment(date, new Date()) : full;
  return (
    <time dateTime={at} title={full}>
      {inside ? words[0].toLowerCase() + words.slice(1) : words}
    </time>
  );
}

/** Only the day, for something that is planned or long ago. */
export function Day({ at }) {
  const date = new Date(at);
  const ready = useReady();
  return (
    <time dateTime={at} className="whitespace-nowrap">
      {date.toLocaleDateString("en-GB", { dateStyle: "long", timeZone: ready ? undefined : "UTC" })}
    </time>
  );
}

/** The server knows only the day here, in UTC, so there is no time to show. */
export const SeenOn = ({ day }) => (
  <time dateTime={day} suppressHydrationWarning className="whitespace-nowrap">
    {dayWords(day)}
  </time>
);
