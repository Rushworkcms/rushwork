"use client";

import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { TextLink } from "@/components/ui/text-link";
import { dropUpload, SCANNER_SILENT, sizeText, upload } from "@/lib/media";

const AT_ONCE = 3;

/**
 * Several uploads, three at a time. `onReady(media)` is called for each file that passed the check.
 * `add(files, { mostBytes, folder, replaces })` starts them.
 * With `endsHere`, they stop when the component goes away. Otherwise they go on, and `onReady` is still called.
 */
export function useUploads({ base, onReady, endsHere = false }) {
  const [items, setItems] = useState([]);
  const waiting = useRef([]);
  /** By item, how to stop what runs and what the server keeps for another try. */
  const open = useRef(new Map());
  const running = useRef(0);
  const count = useRef(0);
  const ready = useRef(onReady);
  useEffect(() => {
    ready.current = onReady;
  });
  // Once the server has a file, leaving the page stops nothing.
  const sending = items.some(({ problem, sent }) => !problem && typeof sent === "number");

  useEffect(() => {
    if (!sending) return;
    const ask = (event) => event.preventDefault();
    window.addEventListener("beforeunload", ask);
    return () => window.removeEventListener("beforeunload", ask);
  }, [sending]);

  useEffect(() => {
    if (!endsHere) return;
    const all = open.current;
    return () => {
      waiting.current = [];
      for (const { stop, before } of all.values()) {
        stop.abort();
        if (before) dropUpload(base, before.id);
      }
      all.clear();
    };
  }, [base, endsHere]);

  const change = (id, more) => setItems((all) => all.map((item) => (item.id === id ? { ...item, ...more } : item)));
  function forget(id) {
    open.current.delete(id);
    setItems((all) => all.filter((item) => item.id !== id));
  }

  async function work() {
    if (running.current >= AT_ONCE) return;
    const next = waiting.current.shift();
    if (!next) return;
    running.current += 1;
    let place = true;
    const letNext = () => {
      if (!place) return;
      place = false;
      running.current -= 1;
      work();
    };
    const answer = await upload(base, next.file, {
      ...next.to,
      sent: next.before,
      signal: next.stop.signal,
      tell: (sent) => {
        change(next.id, { sent });
        // A silent scanner can take hours, and the other files must not wait for that.
        if (sent === "scanner") letNext();
      },
    });
    letNext();
    if (next.stop.signal.aborted) {
      // It was stopped a moment too late for `upload` to see it.
      const late = answer.media ?? answer.sent;
      if (late) dropUpload(base, late.id);
      return;
    }
    if (answer.problem) {
      open.current.set(next.id, { stop: next.stop, before: answer.sent });
      change(next.id, { problem: answer.problem, again: answer.again, before: answer.sent });
      return;
    }
    forget(next.id);
    if (answer.media) ready.current(answer.media);
  }

  function start(item) {
    open.current.set(item.id, { stop: item.stop });
    waiting.current.push(item);
    work();
  }

  function add(files, to) {
    const added = [...files].map((file) => ({
      id: (count.current += 1),
      file,
      to,
      name: file.name,
      sent: 0,
      stop: new AbortController(),
    }));
    setItems((all) => [...all, ...added]);
    added.forEach(start);
  }

  function again(item) {
    const next = { ...item, sent: 0, problem: undefined, stop: new AbortController() };
    change(item.id, next);
    start(next);
  }

  function remove(item) {
    item.stop.abort();
    waiting.current = waiting.current.filter(({ id }) => id !== item.id);
    // A file that arrived whole is checked and kept without this page. Only one that nothing else can use goes.
    if (item.problem && item.before && (endsHere || !item.before.whole)) dropUpload(base, item.before.id);
    forget(item.id);
  }
  return { items, add, again, remove };
}

/** A button that opens the file window of the computer. */
export function UploadButton({ many = true, onFiles, children, ...props }) {
  const input = useRef(null);
  return (
    <>
      <input
        ref={input}
        type="file"
        multiple={many}
        hidden
        onChange={({ target }) => {
          if (target.files.length) onFiles(target.files);
          target.value = "";
        }}
      />
      <Button onClick={() => input.current.click()} {...props}>
        {children}
      </Button>
    </>
  );
}

function words({ sent, file }) {
  if (sent === "scanner") return SCANNER_SILENT;
  if (sent === "checking") return "Checking the file...";
  return sent ? `${sizeText(Math.floor(sent * file.size))} of ${sizeText(file.size)} sent` : "Waiting...";
}

/** What is on its way, and what did not work. A problem stays until somebody removes it. */
export function UploadList({ items, again, remove, className = "", rowClassName = "" }) {
  if (!items.length) return null;
  return (
    <ul aria-label="Uploads" className={`divide-y ${className}`}>
      {items.map((item) => {
        const { id, name, sent, problem } = item;
        const share = typeof sent === "number" ? Math.round(sent * 100) : 100;
        return (
          <li key={id} className={`flex flex-wrap items-center justify-between gap-x-6 gap-y-2 py-3 ${rowClassName}`}>
            <div className="min-w-0 flex-1 basis-60">
              <span className="block font-medium wrap-anywhere">{name}</span>
              {problem ? (
                <span role="alert" className="block text-sm text-danger">
                  {problem}
                </span>
              ) : (
                <span className="block text-sm text-muted">{words(item)}</span>
              )}
            </div>
            <div className="flex items-center gap-3 max-sm:w-full">
              {!problem && sent !== "scanner" && (
                <div
                  role="progressbar"
                  aria-label={`Upload of ${name}`}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={share}
                  className="h-1 w-40 bg-selected max-sm:flex-1"
                >
                  <div className="h-full bg-foreground" style={{ width: `${share}%` }} />
                </div>
              )}
              {problem && item.again && (
                <Button size="compact" aria-label={`Try again: ${name}`} onClick={() => again(item)}>
                  Try again
                </Button>
              )}
              <Button
                variant="ghost"
                size="compact"
                aria-label={`${problem ? "Remove" : "Cancel"} ${name}`}
                onClick={() => remove(item)}
              >
                {problem ? "Remove" : "Cancel"}
              </Button>
            </div>
          </li>
        );
      })}
    </ul>
  );
}

export const NoStorage = () => (
  <>
    This server has no storage for files yet. The person who runs it can{" "}
    <TextLink href="/docs/run/storage">set one up</TextLink>.
  </>
);
