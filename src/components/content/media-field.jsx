"use client";

import { useEffect, useRef, useState } from "react";

import { MediaPicture, MediaTile } from "@/components/content/media-picture";
import { NoStorage, UploadButton, UploadList, useUploads } from "@/components/content/uploads";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { moved, OrderedRows } from "@/components/ui/order";
import { Select } from "@/components/ui/select";
import { TextLink } from "@/components/ui/text-link";
import { get } from "@/lib/api-client";
import { factsOf, folderOptions } from "@/lib/media";
import { generalProblem } from "@/lib/problems";

/** Finds files by name or folder, or uploads new ones. Opens in place, and Escape closes it. */
export function Picker({ base, id, label, shape, mayUpload, without, onChoose, onClose }) {
  const [query, setQuery] = useState("");
  const [folder, setFolder] = useState("");
  const [folders, setFolders] = useState([]);
  const [found, setFound] = useState(null);
  const [waits, setWaits] = useState(false);
  const wanted = shape.kinds.join(",");
  const asked = new URLSearchParams({
    kinds: wanted,
    ...(query && { q: query }),
    ...(folder && { folder }),
  }).toString();
  const newest = useRef(asked);
  const uploads = useUploads({
    base,
    onReady: (media) => {
      if (shape.kinds.includes(media.kind)) return onChoose(media, shape.many);
      setFound((before) => ({
        ...before,
        wrong: `${media.name} is in the library now, but this field takes no such file.`,
      }));
    },
  });

  useEffect(() => {
    newest.current = asked;
    const wait = setTimeout(
      async () => {
        const { data, error } = await get(`${base}/media?${asked}`);
        if (newest.current === asked) setFound(error ? { problem: generalProblem(error).text } : data);
      },
      query ? 250 : 0,
    );
    return () => clearTimeout(wait);
  }, [base, query, asked]);

  useEffect(() => {
    let current = true;
    // Without the folders, the search still finds every file.
    get(`${base}/media/folders`).then(({ data }) => current && data && setFolders(data.folders));
    return () => {
      current = false;
    };
  }, [base]);

  async function showMore() {
    if (waits) return;
    setWaits(true);
    const { data, error } = await get(`${base}/media?${asked}&after=${found.media.at(-1).id}`);
    setWaits(false);
    if (newest.current !== asked) return;
    setFound((before) =>
      error ? { ...before, wrong: generalProblem(error).text } : { ...data, media: [...before.media, ...data.media] },
    );
  }

  const files = found?.media?.filter((file) => !without.includes(file.id)) ?? [];
  const nothing = query || folder ? "No file here fits." : "There is no file to choose yet.";
  return (
    <div
      role="group"
      aria-label={`Choose for ${label}`}
      onKeyDown={(event) => event.key === "Escape" && onClose()}
      className="@container flex flex-col gap-4 border-y py-4"
    >
      <div className="grid gap-4 @lg:grid-cols-2">
        <Field
          label="Find by name"
          name={`${id}-search`}
          autoFocus
          value={query}
          onChange={({ target }) => setQuery(target.value)}
        />
        {folders.length > 0 && (
          <Select
            label="Folder"
            name={`${id}-folder`}
            value={folder}
            onChange={({ target }) => setFolder(target.value)}
            options={[["", "Every folder"], ...folderOptions(folders)]}
          />
        )}
      </div>
      <div className="flex flex-wrap gap-2">
        {mayUpload && found?.most_bytes && (
          <UploadButton
            size="compact"
            many={shape.many}
            onFiles={(files) => uploads.add(files, { mostBytes: found.most_bytes, folder: folder || undefined })}
          >
            Upload from this computer
          </UploadButton>
        )}
        <Button variant="ghost" size="compact" onClick={onClose}>
          Close
        </Button>
      </div>
      {mayUpload && found && "most_bytes" in found && !found.most_bytes && (
        <p className="text-sm text-muted">
          <NoStorage />
        </p>
      )}
      <UploadList {...uploads} className="border-t" />
      <p role="status" className="text-sm text-muted">
        {!found
          ? "Searching..."
          : (found.problem ??
            found.wrong ??
            (files.length ? `${files.length}${found.more ? " of more" : ""} found` : nothing))}
      </p>
      {files.length > 0 && (
        <ul className="grid max-h-[480px] grid-cols-2 gap-x-2 gap-y-3 overflow-y-auto @lg:grid-cols-3 @2xl:grid-cols-4">
          {files.map((file) => (
            <li key={file.id}>
              <button
                type="button"
                onClick={() => onChoose(file)}
                className="w-full rounded-md p-2 text-left hover:bg-subtle focus-visible:-outline-offset-2"
              >
                <MediaTile media={file} />
                <span className="mt-2 block truncate font-medium" title={file.name}>
                  {file.name}
                </span>
                <span className="block text-sm text-muted">{factsOf(file)}</span>
              </button>
            </li>
          ))}
          {found.more && (
            <li className="col-span-full p-2">
              <Button size="compact" aria-disabled={waits} onClick={showMore}>
                {waits ? "Loading..." : "Show more"}
              </Button>
            </li>
          )}
        </ul>
      )}
    </div>
  );
}

/** One file, or several in an order. The value is the ID, or a list of them. */
export function MediaField({ base, id, label, hint, side, problem, shape, value, disabled, mayUpload, onChange }) {
  const [open, setOpen] = useState(false);
  const [known, setKnown] = useState({});
  const opener = useRef(null);
  const ids = shape.many ? (value ?? []) : value ? [value] : [];
  // Several uploads can end before the next drawing, so each one adds to the newest list.
  const newest = useRef(ids);
  useEffect(() => {
    newest.current = ids;
  });
  const missing = ids.filter((one) => !(one in known)).join(",");

  useEffect(() => {
    if (!missing) return;
    let current = true;
    get(`${base}/media?ids=${missing}`).then(({ data }) => {
      if (!current || !data) return;
      const read = Object.fromEntries(missing.split(",").map((one) => [one, null]));
      for (const file of data.media) read[file.id] = file;
      setKnown((before) => ({ ...before, ...read }));
    });
    return () => {
      current = false;
    };
  }, [base, missing]);

  function close() {
    setOpen(false);
    requestAnimationFrame(() => opener.current?.focus());
  }
  function change(next) {
    newest.current = next;
    onChange(shape.many ? (next.length ? next : undefined) : next[0]);
  }
  const nameOf = (one) => (one in known ? (known[one]?.name ?? "A deleted file") : "Loading...");

  return (
    <div role="group" aria-labelledby={`${id}-label`} className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <span id={`${id}-label`} className="font-medium">
          {label}
        </span>
        {side}
      </div>
      {hint && <p className="text-sm text-muted">{hint}</p>}
      {ids.length > 0 && (
        <OrderedRows
          label={label}
          disabled={disabled || !shape.many}
          onMove={(from, to) => change(moved(ids, from, to))}
          rows={ids.map((one) => ({
            id: one,
            name: nameOf(one),
            content: (
              <span className="flex items-center gap-3 py-1">
                {known[one] && <MediaPicture media={known[one]} />}
                <span className="min-w-0 wrap-anywhere">
                  {known[one] ? (
                    <TextLink href={`${base}/media/${one}`} target="_blank">
                      {nameOf(one)}
                    </TextLink>
                  ) : (
                    <span className="text-muted">{nameOf(one)}</span>
                  )}
                  {known[one] && !Object.keys(known[one].descriptions).length && known[one].kind === "image" && (
                    <span className="block text-sm text-muted">Has no description yet</span>
                  )}
                </span>
              </span>
            ),
            actions: !disabled && (
              <Button
                variant="ghost"
                size="compact"
                aria-label={`Remove ${nameOf(one)}`}
                onClick={() => change(ids.filter((other) => other !== one))}
              >
                Remove
              </Button>
            ),
          }))}
        />
      )}
      {open ? (
        <Picker
          base={base}
          id={id}
          label={label}
          shape={shape}
          mayUpload={mayUpload}
          without={ids}
          onClose={close}
          onChoose={(file, stay) => {
            setKnown((before) => ({ ...before, [file.id]: file }));
            change(shape.many ? [...newest.current, file.id] : [file.id]);
            if (!stay) close();
          }}
        />
      ) : (
        !disabled && (
          <Button id={id} ref={opener} size="compact" className="self-start" onClick={() => setOpen(true)}>
            {shape.many ? "Add file" : ids.length ? "Choose another file" : "Choose file"}
          </Button>
        )
      )}
      {disabled && !ids.length && <p className="text-muted">Empty</p>}
      {problem && (
        <p id={`${id}-problem`} className="text-sm text-danger">
          {problem}
        </p>
      )}
    </div>
  );
}
