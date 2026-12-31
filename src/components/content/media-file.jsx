"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { DownloadSimpleIcon, XIcon } from "@phosphor-icons/react";

import { MediaWords } from "@/components/content/media-details";
import { Openness } from "@/components/content/media-files";
import { useMedia, useMediaQuestions, useStartAtTop } from "@/components/content/media-space";
import { entryTitle } from "@/components/content/reference";
import { UploadButton, UploadList, useUploads } from "@/components/content/uploads";
import { PageTitle } from "@/components/layout/beside";
import { BackLink, News, Tabs } from "@/components/layout/page";
import { EventList } from "@/components/project/events";
import { Button } from "@/components/ui/button";
import { CopyButton } from "@/components/ui/copy-button";
import { Facts } from "@/components/ui/facts";
import { Note } from "@/components/ui/note";
import { Question } from "@/components/ui/question";
import { RowAction } from "@/components/ui/row-actions";
import { RowMenu } from "@/components/ui/row-menu";
import { Select } from "@/components/ui/select";
import { Status } from "@/components/ui/status";
import { TextLink } from "@/components/ui/text-link";
import { Day, When } from "@/components/ui/when";
import { send } from "@/lib/api-client";
import { PLACES } from "@/lib/environments";
import {
  downloadAt,
  dropUpload,
  fileAt,
  folderOptions,
  lengthText,
  listAt,
  MEDIA_KINDS,
  pathOf,
  pictureAt,
  refusedText,
  SCANNER_SILENT,
  sizeText,
} from "@/lib/media";
import { generalProblem } from "@/lib/problems";
import { together } from "@/lib/together";

const ONE = { image: "picture", video: "video", audio: "sound", file: "document" };

const IN_USE = "Entries show it. Take it out of them first. They are listed under Usage.";
const explain = (error) =>
  ({
    is_share_picture: "It is the share picture of your websites. Choose another one in the settings first.",
    in_use: IN_USE,
    is_live: "A website shows it now. Take the entries offline first. They are listed under Usage.",
    infected: "The virus scanner found something in this file, so it cannot come back.",
    other_kind: "The new file is of another kind. Choose one of the same kind.",
    not_ready: "The new file was not accepted.",
    no_scanner: "This server has no virus scanner any more.",
  })[error.code];

function Look({ file, description }) {
  const shape = "max-h-[480px] max-w-full rounded-md";
  if (file.kind === "image") {
    return (
      <img
        src={pictureAt(file, 1280)}
        alt={description || "No description yet"}
        width={file.width}
        height={file.height}
        className={`${shape} h-auto w-auto bg-subtle object-contain`}
      />
    );
  }
  if (file.kind === "video") {
    return (
      <video
        controls
        preload="metadata"
        src={file.url}
        poster={file.poster ?? undefined}
        aria-label={description || file.name}
        className={shape}
      />
    );
  }
  if (file.kind === "audio") {
    return <audio controls preload="metadata" src={file.url} aria-label={file.name} className="w-full max-w-[480px]" />;
  }
  return null;
}

function State({ file }) {
  if (file.deleted_at) {
    return (
      <Note tone="archived">
        {file.problem === "infected" ? `${refusedText("infected")} ` : ""}It is in the trash, and will be erased on{" "}
        <Day at={file.erase_at} />.
      </Note>
    );
  }
  if (file.state === "refused")
    return <Note tone="danger">{refusedText(file.problem)} It is removed after a day.</Note>;
  if (file.state === "checking") {
    return (
      <Note tone="wait">
        {file.waits_for_scanner ? SCANNER_SILENT : "The server checks this file. That takes a few seconds."}
      </Note>
    );
  }
  if (file.state === "waiting") {
    return <Note tone="wait">The upload did not end. If nothing more arrives, it is removed after a day.</Note>;
  }
  return null;
}

function Scan({ file, scans }) {
  if (file.waits_for_scanner) return <Status tone="wait">Waits for the scanner</Status>;
  if (file.scanned_at) {
    return (
      <span>
        <Status tone="success">Nothing found</Status>
        <span className="block text-sm text-muted">
          <When at={file.scanned_at} />
        </span>
      </span>
    );
  }
  return <Status tone="muted">{scans ? "Not looked at yet" : "This server has no scanner"}</Status>;
}

function AboutFile({ file, scans }) {
  const { base, tree } = useMedia();
  const folders = pathOf(tree.folders, file.folder);
  const isPublic = file.visibility === "public";
  return (
    <Facts
      narrow
      rows={[
        ...(file.width ? [["Pixels", `${file.width} by ${file.height}`]] : []),
        ...(file.seconds ? [["Length", lengthText(file.seconds)]] : []),
        ["Size", sizeText(file.bytes)],
        ...(file.kind ? [["Kind", `${MEDIA_KINDS[file.kind][0]}, ${file.content_type}`]] : []),
        [
          "Folder",
          folders.length ? (
            <TextLink href={listAt(base, { folder: file.folder })}>
              {folders.map(({ name }) => name).join(" / ")}
            </TextLink>
          ) : (
            "None"
          ),
        ],
        [
          "Address",
          <span key="address">
            <Openness visibility={file.visibility} />
            <span className="block text-sm text-muted">
              {isPublic ? "Everyone who knows it can open the file." : "Only people in this project can open the file."}
            </span>
            {isPublic && <code className="block font-mono text-sm break-all">{file.url}</code>}
          </span>,
        ],
        ...(isPublic && file.sizes.length
          ? [
              [
                "Copies",
                <span key="copies">
                  {file.sizes.map(({ width, url }, index) => (
                    <span key={width}>
                      {index > 0 && ", "}
                      <TextLink href={url} target="_blank" rel="noreferrer">
                        {width}
                      </TextLink>
                    </span>
                  ))}{" "}
                  pixels wide
                </span>,
              ],
            ]
          : []),
        ["Virus scan", <Scan key="scan" file={file} scans={scans} />],
        [
          "Uploaded",
          <span key="uploaded">
            <When at={file.uploaded_at} />
            {file.uploaded_by && ` by ${file.uploaded_by}`}
          </span>,
        ],
        ...(file.checksum
          ? [
              [
                "SHA-256",
                <code key="sum" className="font-mono text-xs break-all">
                  {file.checksum}
                </code>,
              ],
            ]
          : []),
      ]}
    />
  );
}

/** New content for the same file. Everything that shows it changes with it. */
function Replace({ file, mostBytes, onNo, onDone }) {
  const { base } = useMedia();
  const [problem, setProblem] = useState(null);
  const [working, setWorking] = useState(false);
  const uploads = useUploads({
    base,
    endsHere: true,
    onReady: async ({ id }) => {
      setWorking(true);
      const { data, error } = await send("POST", `${base}/media/${file.id}/replace`, { with: id });
      setWorking(false);
      if (!error) return onDone(data);
      setProblem(explain(error) ?? generalProblem(error).text);
      // Nothing else can use it, and it would count toward the storage for a day.
      dropUpload(base, id);
    },
  });
  const busy = working || uploads.items.length > 0;
  return (
    <div role="group" aria-label={`Replace ${file.name}`} className="flex flex-col items-start gap-3">
      <div className="flex flex-col gap-1">
        <h2 className="font-medium">Replace this file</h2>
        <p className="text-muted">
          Every place that shows it changes at once, also on your website. The new file must be a {ONE[file.kind]} too.
          This version can be restored for 30 days.
        </p>
      </div>
      {problem && (
        <Note role="alert" tone="danger">
          {problem}
        </Note>
      )}
      <UploadList {...uploads} className="w-full border-y" />
      {working && <p role="status">Putting the new file in its place...</p>}
      <div className="flex flex-wrap gap-3">
        {/* Once the server puts the file in its place, nobody can stop that. */}
        <Button autoFocus size="compact" aria-disabled={working} onClick={() => !working && onNo()}>
          Cancel
        </Button>
        {!busy && (
          <UploadButton
            many={false}
            size="compact"
            variant="primary"
            onFiles={(files) => {
              setProblem(null);
              uploads.add(files, { mostBytes, replaces: file.id });
            }}
          >
            Choose the new {ONE[file.kind]}
          </UploadButton>
        )}
      </div>
    </div>
  );
}

function Move({ file, folders, onNo, onYes }) {
  const [folder, setFolder] = useState(file.folder ?? "");
  return (
    <Question
      tone="primary"
      title="Move this file"
      text="Its address and the entries stay the same."
      yes="Move"
      working="Moving..."
      onNo={onNo}
      onYes={() => onYes(folder)}
    >
      <Select
        label="To"
        name="move-to"
        value={folder}
        onChange={({ target }) => setFolder(target.value)}
        options={[["", "No folder"], ...folderOptions(folders)]}
      />
    </Question>
  );
}

function Usage({ file, uses, types, versions, may, questions, setNews }) {
  const { base } = useMedia();
  const { asking, ask, close, act } = questions;
  const live = uses.live_in.map((kind) => PLACES[kind].toLowerCase());
  return (
    <>
      <section className="flex flex-col gap-3">
        <h2 className="font-medium">Shown by</h2>
        <p className="text-muted">
          {live.length
            ? `Websites get it now, in ${together(live)}. So it cannot go to the trash or become private.`
            : uses.entries.length || uses.is_share_picture
              ? "No website gets it from an entry yet. As long as something uses it, it cannot go to the trash."
              : "Nothing uses it. It can go to the trash without a gap anywhere."}
        </p>
        {(uses.entries.length > 0 || uses.is_share_picture) && (
          <ul className="divide-y border-y">
            {uses.is_share_picture && (
              <li className="py-2">
                <TextLink href={`${base}/settings/website`}>The share picture of your websites</TextLink>
              </li>
            )}
            {uses.entries.map((entry) => (
              <li key={entry.id} className="py-2">
                <TextLink href={`${base}/content/${entry.id}`}>{entryTitle(entry)}</TextLink>
                <span className="block text-sm text-muted">{types.find(({ key }) => key === entry.type)?.name}</span>
              </li>
            ))}
          </ul>
        )}
        {uses.more && <p className="text-sm text-muted">And others. These are the ones that changed last.</p>}
      </section>
      <section className="flex flex-col gap-3">
        <h2 className="font-medium">Earlier versions</h2>
        {versions.length === 0 && <p className="text-muted">There is no earlier version.</p>}
        {versions.length > 0 && (
          <ul className="divide-y border-y">
            {versions.map((version) => (
              <li key={version.id} className="flex flex-col gap-3 py-3">
                {asking === `erase-${version.id}` ? (
                  <Question
                    title="Erase this version?"
                    text="Nobody can bring it back. Its address stops working at once."
                    yes="Erase version"
                    working="Erasing..."
                    onNo={close}
                    onYes={() =>
                      act("DELETE", `${base}/media/${file.id}/versions/${version.id}`, {
                        explain,
                        done: () => void setNews("The version is erased."),
                      })
                    }
                  />
                ) : asking === `restore-${version.id}` ? (
                  <Question
                    tone="primary"
                    title="Restore this version?"
                    text="Every place that shows the file changes at once. What it holds now becomes an earlier version."
                    yes="Restore version"
                    working="Restoring..."
                    onNo={close}
                    onYes={() =>
                      act("POST", `${base}/media/${file.id}/versions/${version.id}/restore`, {
                        explain,
                        done: () => void setNews("The version is restored."),
                      })
                    }
                  />
                ) : (
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="min-w-0">
                      <p>
                        Until <When at={version.replaced_at} inside />
                        {version.replaced_by && `, replaced by ${version.replaced_by}`}
                      </p>
                      <p className="text-sm text-muted">
                        {[
                          version.width && `${version.width} by ${version.height}`,
                          sizeText(version.bytes),
                          version.visibility === "public" ? "still public" : "private",
                        ]
                          .filter(Boolean)
                          .join(", ")}
                        . Erased on <Day at={version.erase_at} />.
                      </p>
                    </div>
                    <div className="flex gap-2 empty:hidden">
                      {may("media.replace") && (
                        <Button size="compact" onClick={(event) => ask(`restore-${version.id}`, event)}>
                          Restore
                        </Button>
                      )}
                      {may("media.delete") && (
                        <Button size="compact" variant="danger" onClick={(event) => ask(`erase-${version.id}`, event)}>
                          Erase
                        </Button>
                      )}
                    </div>
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  );
}

const TABS = { details: "Details", usage: "Usage", activity: "Activity" };

/** One file. Beside the list it is a narrow column, and below 1400px a page of its own. */
export function MediaFile({ file, place, tab, list, languages, uses, types, versions, activity }) {
  const { base, tree, may, news, setNews } = useMedia();
  const questions = useMediaQuestions();
  const top = useStartAtTop();
  const { ask, asking, close, act, router } = questions;
  const main = languages.find(({ main }) => main).code;
  const usable = file.state === "ready" && !file.deleted_at;
  const waits = file.state === "checking" || (usable && file.waits_for_scanner);
  const inTrash = Boolean(file.deleted_at || place.trash);
  const back = listAt(base, inTrash && !place.trash ? { trash: true } : place);
  const folder = tree.folders.find(({ id }) => id === place.folder);
  const isPublic = file.visibility === "public";
  const refresh = (text) => {
    setNews(text);
    router.refresh();
  };

  useEffect(() => {
    if (!waits) return;
    const timer = setInterval(() => router.refresh(), file.waits_for_scanner ? 10_000 : 2000);
    return () => clearInterval(timer);
  }, [waits, file.waits_for_scanner, router]);

  const mayReplace = may("media.replace") && Boolean(list.most_bytes);
  const more = usable
    ? [
        may("media.edit") && { name: "Move to a folder", ask: (event) => ask("move", event) },
        mayReplace && { name: "Replace", ask: (event) => ask("replace", event) },
        may("media.open") && {
          name: isPublic ? "Make private" : "Make public",
          ask: (event) => ask("visibility", event),
        },
        may("media.edit") &&
          list.scans &&
          !file.waits_for_scanner && { name: "Look for viruses again", ask: (event) => ask("scan", event) },
        may("media.delete") && { name: "Move to trash", danger: true, ask: (event) => ask("trash", event) },
      ].filter(Boolean)
    : [];

  return (
    <>
      <News news={news} />
      <BackLink href={back}>{inTrash ? "Trash" : (folder?.name ?? "All files")}</BackLink>
      <div ref={top} className="flex items-start justify-between gap-3 px-edge pt-5 pb-4">
        <PageTitle>{file.name}</PageTitle>
        <div className="-mt-1 -mr-2 flex shrink-0">
          {!asking && more.length > 0 && <RowMenu label={`More for ${file.name}`} links={[]} questions={more} />}
          <Button asChild variant="ghost" size="icon" className="max-[1399.98px]:hidden">
            <Link href={back} scroll={false} aria-label={`Close ${file.name}`}>
              <XIcon size={16} aria-hidden="true" />
            </Link>
          </Button>
        </div>
      </div>
      <div className="flex flex-col gap-4 px-edge pb-4 empty:hidden">
        <State file={file} />
        {file.state === "ready" && file.url && <Look file={file} description={file.descriptions[main]} />}
        {usable && !asking && (
          <div className="flex flex-wrap items-center gap-2">
            <Button asChild size="compact">
              <a href={downloadAt(base, file.id)} download>
                <DownloadSimpleIcon size={16} aria-hidden="true" />
                Download
              </a>
            </Button>
            {isPublic && (
              <CopyButton text={file.url} size="compact">
                Copy address
              </CopyButton>
            )}
          </div>
        )}
        {asking === "move" && (
          <Move
            file={file}
            folders={tree.folders}
            onNo={close}
            onYes={(to) =>
              act("POST", `${base}/media/bulk`, {
                body: { action: "move", ids: [file.id], folder: to || undefined },
                explain: (error) => error.fields?.folder && "The folder is no longer there. Choose another one.",
                done: () =>
                  void setNews(
                    to
                      ? `The file is moved to ${tree.folders.find(({ id }) => id === to).name}.`
                      : "The file is in no folder now.",
                  ),
              })
            }
          />
        )}
        {asking === "replace" && (
          <Replace
            file={file}
            mostBytes={list.most_bytes}
            onNo={close}
            onDone={() => {
              close();
              refresh("The file is replaced.");
            }}
          />
        )}
        {asking === "visibility" && (
          <Question
            tone={isPublic ? "danger" : "primary"}
            title={isPublic ? "Make this file private?" : "Make this file public?"}
            text={
              isPublic
                ? "Its address stops working and never works again. Copies that browsers and other servers keep cannot be taken back."
                : "Everyone who knows the address can open it then, without signing in. Publishing an entry does this by itself."
            }
            yes={isPublic ? "Make private" : "Make public"}
            working="Changing..."
            onNo={close}
            onYes={() =>
              act("POST", `${base}/media/${file.id}/visibility`, {
                body: { visibility: isPublic ? "private" : "public" },
                explain,
                done: () => void setNews(isPublic ? "The file is private." : "The file is public."),
              })
            }
          />
        )}
        {asking === "scan" && (
          <Question
            tone="primary"
            title="Look for viruses again?"
            text="If something is found, the file goes to the trash and no website gets it any more."
            yes="Look again"
            working="Asking..."
            onNo={close}
            onYes={() =>
              act("POST", `${base}/media/${file.id}/scan`, {
                explain,
                done: () => void setNews("The virus scanner looks at the file."),
              })
            }
          />
        )}
        {asking === "trash" && (
          <Question
            title={`Move ${file.name} to the trash?`}
            text="It stays there for 30 days. Its address stops working at once, but copies that browsers and other servers keep can stay for a while."
            yes="Move to trash"
            working="Moving..."
            onNo={close}
            onYes={() =>
              act("DELETE", `${base}/media/${file.id}`, {
                explain,
                done: () => {
                  setNews(`${file.name} is in the trash.`, back);
                  router.push(back);
                },
              })
            }
          />
        )}
        {file.deleted_at && may("media.delete") && <TrashActions file={file} questions={questions} />}
      </div>
      {file.state === "ready" && (
        <div className="border-b [&>nav]:-mb-px">
          <Tabs
            label={`Parts of ${file.name}`}
            current={fileAt(base, file.id, { ...place, tab: tab === "details" ? undefined : tab })}
            tabs={Object.entries(TABS).map(([key, name]) => [
              fileAt(base, file.id, { ...place, tab: key === "details" ? undefined : key }),
              name,
            ])}
          />
        </div>
      )}
      <div className="flex flex-col gap-8 px-edge pt-5 pb-10">
        {tab === "details" && (
          <>
            {usable && may("media.edit") && (
              <MediaWords key={file.id} file={file} languages={languages} onSaved={() => refresh(null)} />
            )}
            <AboutFile file={file} scans={list.scans} />
          </>
        )}
        {tab === "usage" && <Usage {...{ file, uses, types, versions, may, questions, setNews }} />}
        {tab === "activity" &&
          (activity.length ? (
            <EventList events={activity.map((event, index) => ({ id: index, ...event }))} />
          ) : (
            <p className="text-muted">Nothing is recorded about this file.</p>
          ))}
      </div>
    </>
  );
}

/** Back from the trash, or gone for good. A row of the trash only gives files back. */
export function TrashActions({ file, questions, inRow = false }) {
  const { base, setNews } = useMedia();
  const { ask, asking, close, act, router } = questions;
  const path = `${base}/media/${file.id}`;
  if (asking === `erase-${file.id}`) {
    return (
      <Question
        title={`Delete ${file.name} for good?`}
        text="The file and its earlier versions are erased. Nobody can bring them back."
        yes="Delete for good"
        working="Deleting..."
        onNo={close}
        onYes={() =>
          act("POST", `${path}/erase`, {
            explain,
            done: () => {
              const trash = listAt(base, { trash: true });
              setNews(`${file.name} is erased.`, trash);
              router.push(trash);
            },
          })
        }
      />
    );
  }
  async function restore() {
    const text = await act("POST", `${path}/restore`, {
      explain,
      done: () => void setNews(`${file.name} is back. It is private until something with it is published.`),
    });
    if (text) setNews({ tone: "danger", text });
  }
  const mayRestore = file.problem !== "infected";
  if (inRow) {
    return (
      mayRestore && (
        <RowAction aria-label={`Restore ${file.name}`} onClick={restore}>
          Restore
        </RowAction>
      )
    );
  }
  return (
    <div className="flex flex-wrap gap-2">
      {mayRestore && (
        <Button size="compact" aria-label={`Restore ${file.name}`} onClick={restore}>
          Restore
        </Button>
      )}
      <Button
        size="compact"
        variant="danger"
        aria-label={`Delete for good: ${file.name}`}
        onClick={(event) => ask(`erase-${file.id}`, event)}
      >
        Delete for good
      </Button>
    </div>
  );
}
