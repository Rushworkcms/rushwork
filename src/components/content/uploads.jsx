"use client";

import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { TextLink } from "@/components/ui/text-link";
import { upload } from "@/lib/media";

const AT_ONCE = 3;

/** `onReady(media)` is called for each file that passed the check. */
export function useUploads({ base, mostBytes, onReady }) {
  const [items, setItems] = useState([]);
  const waiting = useRef([]);
  const running = useRef(0);
  const count = useRef(0);
  const busy = items.some(({ problem }) => !problem);

  useEffect(() => {
    if (!busy) return;
    const ask = (event) => event.preventDefault();
    window.addEventListener("beforeunload", ask);
    return () => window.removeEventListener("beforeunload", ask);
  }, [busy]);

  async function work() {
    if (running.current >= AT_ONCE) return;
    const next = waiting.current.shift();
    if (!next) return;
    running.current += 1;
    const change = (more) => setItems((all) => all.map((item) => (item.id === next.id ? { ...item, ...more } : item)));
    const { media, problem } = await upload(base, next.file, mostBytes, (sent) => change({ sent }));
    running.current -= 1;
    if (problem) change({ problem });
    else {
      setItems((all) => all.filter(({ id }) => id !== next.id));
      onReady(media);
    }
    work();
  }

  function add(files) {
    const added = [...files].map((file) => ({ id: (count.current += 1), file, name: file.name, sent: 0 }));
    waiting.current.push(...added);
    setItems((all) => [...all.filter(({ problem }) => !problem), ...added]);
    added.forEach(work);
  }
  return { items, add, forget: (id) => setItems((all) => all.filter((item) => item.id !== id)) };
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

/** What is on its way, and what was refused. */
export function UploadList({ items, forget, className = "" }) {
  if (!items.length) return null;
  return (
    <ul aria-label="Uploads" className={`divide-y ${className}`}>
      {items.map(({ id, name, sent, problem }) => (
        <li key={id} className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 py-3">
          <div className="min-w-0 flex-1 basis-60">
            <span className="block font-medium wrap-anywhere">{name}</span>
            {problem ? (
              <span role="alert" className="block text-danger">
                {problem}
              </span>
            ) : (
              <span className="block text-sm text-muted">
                {sent === "checking" ? "Checking the file..." : sent ? `${Math.round(sent * 100)}% sent` : "Waiting..."}
              </span>
            )}
          </div>
          {problem ? (
            <Button size="compact" aria-label={`Hide ${name}`} onClick={() => forget(id)}>
              Hide
            </Button>
          ) : (
            <div
              role="progressbar"
              aria-label={`Upload of ${name}`}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={sent === "checking" ? 100 : Math.round(sent * 100)}
              className="h-1 w-40 bg-selected max-sm:w-full"
            >
              <div className="h-full bg-foreground" style={{ width: `${sent === "checking" ? 100 : sent * 100}%` }} />
            </div>
          )}
        </li>
      ))}
    </ul>
  );
}

export const NoStorage = () => (
  <>
    This server has no storage for files yet. The person who runs it can{" "}
    <TextLink href="/docs/run/storage">set one up</TextLink>.
  </>
);
