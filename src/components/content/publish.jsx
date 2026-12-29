"use client";

import { useState } from "react";

import { entryTitle } from "@/components/content/reference";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { MomentField } from "@/components/ui/moment-field";
import { Question } from "@/components/ui/question";
import { Select } from "@/components/ui/select";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { languageName } from "@/lib/languages";

export const PLACES = { production: "Production", staging: "Staging", development: "Development" };

const STATES = { draft: ["muted", "Draft"], changed: ["wait", "Live, with changes"], live: ["success", "Live"] };

/** How an entry compares with production. */
export function EntryState({ state }) {
  const [tone, words] = STATES[state];
  return <Status tone={tone}>{words}</Status>;
}

const visitors = (place) =>
  place === "production"
    ? "Visitors of your website get it at once."
    : `Websites and keys of ${PLACES[place].toLowerCase()} get it at once. Production does not change.`;

/** Now, or at a time. `value` is `null` for now, and empty while the time is missing. */
function PlanTime({ value, onChange }) {
  return (
    <>
      <Choice
        label="When"
        name="when"
        options={[
          ["now", "Now"],
          ["later", "At a time"],
        ]}
        onChange={(when) => onChange(when === "now" ? null : "")}
      />
      {value !== null && (
        <MomentField
          label="Date and time"
          name="plan-at"
          hint="In your own time zone, up to a year ahead."
          value={value}
          onChange={(at) => onChange(at ?? "")}
        />
      )}
    </>
  );
}

/** `onPublish(place, at)` returns the text of a problem that belongs here. `at` is empty for now. */
export function PublishQuestion({ number, language, several, environments, waits, onPublish, onNo }) {
  const [place, setPlace] = useState(
    waits ? environments.find(({ kind }) => kind !== "production").kind : "production",
  );
  const [at, setAt] = useState(null);
  const later = at !== null;
  const text = later
    ? "This version goes out, also if a newer one is saved before that. Everything is checked again at that time."
    : visitors(place);
  return (
    <Question
      title={`Publish version ${number}${several ? ` in ${languageName(language)}` : ""}?`}
      text={waits ? `${text} Production waits for the review.` : text}
      yes={later ? "Plan it" : "Publish"}
      no="Not now"
      working={later ? "Planning..." : "Publishing..."}
      tone="primary"
      onNo={onNo}
      onYes={() => (at === "" ? "Choose a date and a time." : onPublish(place, at))}
    >
      <div className="flex flex-col items-start gap-5">
        {environments.length > 1 && (
          <Select
            label="Where"
            name="environment"
            value={place}
            onChange={(event) => setPlace(event.target.value)}
            options={environments
              .filter(({ kind }) => !waits || kind !== "production")
              .map(({ kind }) => [kind, PLACES[kind]])}
          />
        )}
        <PlanTime value={at} onChange={setAt} />
      </div>
    </Question>
  );
}

/** `onOffline(at)` returns the text of a problem that belongs here. `at` is empty for now. */
export function OfflineQuestion({ place, text, onOffline, onNo }) {
  const [at, setAt] = useState(null);
  const later = at !== null;
  return (
    <Question
      title={`Take it off ${PLACES[place].toLowerCase()}?`}
      text={text}
      yes={later ? "Plan it" : "Take offline"}
      working={later ? "Planning..." : "Taking it off..."}
      tone={later ? "primary" : "danger"}
      onNo={onNo}
      onYes={() => (at === "" ? "Choose a date and a time." : onOffline(at))}
    >
      <div className="flex flex-col items-start gap-5">
        <PlanTime value={at} onChange={setAt} />
      </div>
    </Question>
  );
}

const TIMES = {
  in_the_past: "This time has passed. Choose a later one.",
  too_late: "Choose a time within the next year.",
};

/** The words for a time that the server refused. */
export const timeProblem = (error) => TIMES[error.fields?.at];

/** What each environment shows of this entry in this language. */
export function LiveList({ entry, language, number, environments, mayPublish, onOffline }) {
  const shown = environments.filter(({ kind }) => kind === "production" || entry.live.some(at(kind, language)));
  return (
    <div className="flex flex-col gap-1.5">
      <h2 className="font-medium">On websites</h2>
      <ul className="divide-y border-y">
        {shown.map(({ kind }) => {
          const live = entry.live.find(at(kind, language));
          return (
            <li key={kind} className="flex flex-col items-start gap-1 py-2">
              <span className="flex w-full flex-wrap items-baseline justify-between gap-x-3">
                {PLACES[kind]}
                {live ? (
                  <Status tone={live.number === number ? "success" : "wait"}>Version {live.number}</Status>
                ) : (
                  <span className="text-sm text-muted">Not published</span>
                )}
              </span>
              {live && (
                <span className="text-sm text-muted">
                  Published <When inside at={live.published_at} />
                  {live.published_by && ` by ${live.published_by}`}
                </span>
              )}
              {live && mayPublish && (
                <Button
                  size="compact"
                  className="mt-1"
                  aria-label={`Take offline from ${PLACES[kind].toLowerCase()}`}
                  onClick={(event) => onOffline(kind, event)}
                >
                  Take offline
                </Button>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export const at = (kind, language) => (live) => live.environment === kind && live.language === language;

/** After publishing something that points to entries nobody can see. */
export function missingNews(number, missing) {
  const text = `Version ${number} is published.`;
  if (!missing.length) return text;
  const names = missing.slice(0, 3).map(entryTitle).join(", ");
  const others = missing.length > 3 ? ` and ${missing.length - 3} more` : "";
  const one = missing.length === 1;
  return {
    tone: "warning",
    text: `${text} It points to ${names}${others}, and ${one ? "that entry is" : "those entries are"} not published yet. Websites leave ${one ? "it" : "them"} out until then.`,
  };
}
