"use client";

import { useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CaretDownIcon, MagnifyingGlassIcon } from "@phosphor-icons/react";

import { MediaPicture } from "@/components/content/media-picture";
import { NoStorage, UploadButton, UploadList, useUploads } from "@/components/content/uploads";
import { News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { TextLink } from "@/components/ui/text-link";
import { When } from "@/components/ui/when";
import { cn } from "@/lib/cn";
import { MEDIA_KINDS, sizeText } from "@/lib/media";
import { useNews } from "@/lib/news";

const COLUMNS = [
  { name: "Name", width: "w-[46%] @max-3xl:w-auto" },
  { name: "Kind", wide: true },
  { name: "Size", wide: true },
  { name: "Uploaded", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const at = (base, filters) => {
  const query = new URLSearchParams(Object.entries(filters).filter(([, value]) => value));
  return `${base}/media${query.size ? `?${query}` : ""}`;
};

function Filters({ base, filters }) {
  const router = useRouter();
  const form = useRef(null);
  const go = (event) => {
    event?.preventDefault();
    const { kinds, q } = Object.fromEntries(new FormData(form.current));
    router.push(at(base, { kinds, q: q.trim() }));
  };
  return (
    <form ref={form} role="search" onSubmit={go} className="flex flex-wrap gap-3 px-4 pb-5 md:px-8">
      <div className="relative">
        <select
          name="kinds"
          aria-label="Kind"
          defaultValue={filters.kinds ?? ""}
          onChange={() => go()}
          className="h-9 appearance-none rounded-md bg-subtle pr-8 pl-3 font-medium max-md:h-11 max-md:text-lg pointer-coarse:h-11"
        >
          <option value="">Every kind</option>
          {Object.entries(MEDIA_KINDS).map(([kind, [, name]]) => (
            <option key={kind} value={kind}>
              {name}
            </option>
          ))}
        </select>
        <CaretDownIcon
          size={14}
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-muted"
        />
      </div>
      <div className="relative min-w-0 flex-1 sm:max-w-80">
        <MagnifyingGlassIcon
          size={16}
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-muted"
        />
        <input
          name="q"
          type="search"
          aria-label="Search names"
          placeholder="Search names"
          defaultValue={filters.q ?? ""}
          className="h-9 w-full rounded-md border border-transparent bg-subtle pr-3 pl-9 outline-none placeholder:text-muted focus:border-control focus-visible:outline-none max-md:h-11 max-md:text-lg pointer-coarse:h-11"
        />
      </div>
      <Button type="submit" size="compact">
        Search
      </Button>
    </form>
  );
}

function Nothing({ base, filters, mayUpload }) {
  let text = "No file is here yet.";
  if (filters.after) text = "There is nothing older than this.";
  else if (filters.q) text = `No name has "${filters.q}" in it.`;
  else if (filters.kinds) text = "There is no file of this kind yet.";
  else if (mayUpload) text = "No file is here yet. Drop pictures, videos, sound or documents here, or choose them.";
  return (
    <p className="flex flex-wrap items-center gap-3 px-4 py-6 text-muted md:px-8">
      {text}
      {(filters.q || filters.kinds) && <TextLink href={at(base, {})}>Show every file</TextLink>}
    </p>
  );
}

export function MediaLibrary({ project, base, media, more, most_bytes: mostBytes, filters }) {
  const router = useRouter();
  const [news, setNews] = useNews();
  const [over, setOver] = useState(false);
  const done = useRef(0);
  const uploads = useUploads({
    base,
    mostBytes,
    onReady: () => {
      done.current += 1;
      setNews(done.current === 1 ? "The file is uploaded." : `${done.current} files are uploaded.`);
      router.refresh();
    },
  });
  const allowed = project.state === "active" && project.permissions.includes("media.upload");
  const mayUpload = allowed && Boolean(mostBytes);

  function start(files) {
    done.current = 0;
    setNews(null);
    uploads.add(files);
  }
  const holdsFiles = (event) => mayUpload && event.dataTransfer.types.includes("Files");

  return (
    <div
      onDragOver={(event) => {
        if (!holdsFiles(event)) return;
        event.preventDefault();
        setOver(true);
      }}
      onDragLeave={(event) => !event.currentTarget.contains(event.relatedTarget) && setOver(false)}
      onDrop={(event) => {
        if (!holdsFiles(event)) return;
        event.preventDefault();
        setOver(false);
        start(event.dataTransfer.files);
      }}
      className={cn("min-h-full", over && "bg-subtle")}
    >
      <News news={news} />
      <PageHeader
        title="Media"
        description={
          over
            ? "Let go to upload."
            : "Files that entries can show, the newest first. Everyone who has the address of a file can open it."
        }
      >
        {mayUpload && (
          <UploadButton variant="primary" onFiles={start}>
            Upload files
          </UploadButton>
        )}
      </PageHeader>
      {allowed && !mostBytes && (
        <p className="px-4 pb-5 md:px-8">
          <NoStorage />
        </p>
      )}
      <UploadList {...uploads} className="border-t px-4 md:px-8" />
      <Filters key={JSON.stringify(filters)} base={base} filters={filters} />
      <Section>
        {media.length ? (
          <DataTable
            label="Media"
            columns={COLUMNS}
            rows={media.map((file) => {
              const href = `${base}/media/${file.id}`;
              const kind = MEDIA_KINDS[file.kind][0];
              const size = sizeText(file.bytes);
              return {
                id: file.id,
                cells: [
                  <div key="name" className="flex items-center gap-3">
                    <MediaPicture media={file} />
                    <RowName href={href} name={file.name}>
                      <NarrowOnly>
                        {kind}, {size}
                      </NarrowOnly>
                    </RowName>
                  </div>,
                  kind,
                  <span key="size" className="text-muted">
                    {size}
                    {file.width && (
                      <span className="block text-sm">
                        {file.width} by {file.height}
                      </span>
                    )}
                  </span>,
                  <span key="uploaded" className="text-muted">
                    <When at={file.uploaded_at} />
                    {file.uploaded_by && <span className="block text-sm wrap-anywhere">{file.uploaded_by}</span>}
                  </span>,
                  <RowLink key="open" href={href} label={`Open ${file.name}`}>
                    Open
                  </RowLink>,
                ],
              };
            })}
          />
        ) : (
          <Nothing base={base} filters={filters} mayUpload={mayUpload} />
        )}
      </Section>
      {(more || filters.after) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-4 py-5 md:px-8">
          {filters.after && (
            <Button asChild>
              <Link href={at(base, { ...filters, after: "" })}>Newest</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={at(base, { ...filters, after: media.at(-1).id })}>Older</Link>
            </Button>
          )}
        </nav>
      )}
    </div>
  );
}
