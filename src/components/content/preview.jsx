"use client";

import { useCallback, useEffect, useRef, useState } from "react";

import { PLACES } from "@/components/content/publish";
import { entryTitle } from "@/components/content/reference";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { Note } from "@/components/ui/note";
import { TextLink } from "@/components/ui/text-link";
import { send } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

const WIDTHS = [
  ["full", "Full"],
  ["768", "Tablet"],
  ["390", "Phone"],
];

const problemOf = (error) =>
  ["no_preview", "no_address", "entry_deleted"].includes(error.code) ? error.message : generalProblem(error).text;

/**
 * The website itself, in a frame. It asks for the token with a message, and gets it only at the exact origin
 * that the server named. The token never stands in an address.
 */
export function EntryPreview({ base, entry, language, environments }) {
  const frame = useRef(null);
  const [place, setPlace] = useState(environments[0].kind);
  const [width, setWidth] = useState("full");
  const [preview, setPreview] = useState(null);
  const [problem, setProblem] = useState(null);
  const [state, setState] = useState("waiting");

  const start = useCallback(async () => {
    const { data, error } = await send("POST", `${base}/entries/${entry.id}/preview`, {
      environment: place,
      language,
    });
    if (error) return setProblem(problemOf(error));
    setProblem(null);
    setPreview(data);
  }, [base, entry.id, language, place]);

  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the state changes after the server has answered
    start();
  }, [start]);

  // A new token before the old one ends, for as long as somebody looks.
  useEffect(() => {
    if (!preview) return;
    const left = new Date(preview.ends_at) - Date.now() - 60_000;
    const timer = setTimeout(start, Math.max(left, 10_000));
    return () => clearTimeout(timer);
  }, [preview, start]);

  useEffect(() => {
    if (!preview) return;
    const tell = () =>
      frame.current?.contentWindow?.postMessage(
        {
          type: "rushwork:preview",
          token: preview.token,
          ends_at: preview.ends_at,
          entry: { id: entry.id, type: entry.type, language },
        },
        preview.origin,
      );
    const answer = (event) => {
      if (event.source !== frame.current?.contentWindow || event.origin !== preview.origin) return;
      if (event.data?.type !== "rushwork:ready") return;
      setState("connected");
      tell();
    };
    window.addEventListener("message", answer);
    if (state === "connected") tell();
    const timer = setTimeout(() => setState((now) => (now === "waiting" ? "silent" : now)), 8000);
    return () => {
      window.removeEventListener("message", answer);
      clearTimeout(timer);
    };
  }, [preview, state, entry, language]);

  const back = `${base}/content/${entry.id}?language=${language}`;
  return (
    <div className="flex min-h-dvh flex-col">
      <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 border-b px-4 py-3 md:px-8">
        <div className="flex min-w-0 flex-col">
          {/* A full page load, because the rules of this page allow frames and those of the others do not. */}
          <a href={back} className="text-sm underline decoration-control underline-offset-[3px]">
            Back to the entry
          </a>
          <h1 className="text-lg font-medium wrap-anywhere">Preview of {entryTitle(entry)}</h1>
        </div>
        <div className="flex flex-wrap items-center gap-3">
          {environments.length > 1 && (
            <Choice
              label="Website"
              hideLabel
              name="environment"
              options={environments.map(({ kind }) => [kind, PLACES[kind]])}
              onChange={(kind) => {
                setPreview(null);
                setState("waiting");
                setPlace(kind);
              }}
            />
          )}
          <Choice label="Width" hideLabel name="width" options={WIDTHS} onChange={setWidth} />
          <Button
            onClick={() => {
              setState("waiting");
              setPreview(null);
              start();
            }}
          >
            Reload
          </Button>
        </div>
      </div>
      <div role="status" className="empty:hidden">
        {(problem || state === "silent") && (
          <div className="border-b px-4 py-3.5 md:px-8">
            <Note tone={problem ? "danger" : "warning"}>
              {problem ?? (
                <>
                  The website did not ask for the draft, so you may see what visitors see.{" "}
                  <TextLink href="/docs/build/preview">Connect the website</TextLink>
                </>
              )}
            </Note>
          </div>
        )}
      </div>
      {preview && !problem && (
        <iframe
          key={`${preview.origin} ${preview.url}`}
          ref={frame}
          src={preview.url}
          title={`${entryTitle(entry)} on the website`}
          sandbox="allow-scripts allow-same-origin allow-forms"
          className={`bg-white mx-auto min-h-[480px] w-full flex-1 ${{ full: "", 768: "max-w-[768px]", 390: "max-w-[390px]" }[width]}`}
        />
      )}
    </div>
  );
}
