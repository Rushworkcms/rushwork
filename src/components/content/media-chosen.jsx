"use client";

import { useState } from "react";
import { DownloadSimpleIcon, FolderSimpleIcon, TagIcon, TrashIcon } from "@phosphor-icons/react";

import { resultText, useMedia, useMediaQuestions } from "@/components/content/media-space";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Question } from "@/components/ui/question";
import { Select } from "@/components/ui/select";
import { folderOptions, LARGEST_ZIP, MOST_AT_ONCE, zipAt } from "@/lib/media";
import { count } from "@/lib/count";

export const TAG_PROBLEMS = {
  required: "Type a tag.",
  invalid_tag: "A tag has at most 40 characters and no comma.",
  too_many: "A file has at most 20 tags.",
};
const PROBLEMS = {
  folder: () => "The folder is no longer there. Choose another one.",
  tags: (code) => TAG_PROBLEMS[code],
  ids: () => "At most 100 files can be changed at once.",
};
const explain = ({ fields }) => {
  const [[name, code] = []] = Object.entries(fields ?? {});
  return PROBLEMS[name]?.(code);
};

/** `act` for several files. What worked is no longer chosen, and what was refused stays. */
export function useBulk(files) {
  const { base, setNews, setChosen } = useMedia();
  const questions = useMediaQuestions();
  const run = (action, more, text) =>
    questions.act("POST", `${base}/media/bulk`, {
      body: { action, ids: files.map(({ id }) => id), ...more },
      explain,
      done: (data) => {
        setNews(resultText(data, files, text));
        setChosen((before) => ({
          ...before,
          files: before.files.filter(({ id }) => data.refused.some((one) => one.id === id)),
        }));
      },
    });
  return { ...questions, run };
}

const are = (many) => (many === 1 ? "is" : "are");

/**
 * The place at the bottom of the files, for the count, the actions and what they ask.
 * `all` is true once every file of the page is chosen. The button stays then, so nothing moves under the pointer.
 */
export function Bar({ files, onClear, onAll, all, children }) {
  const full = all || files.length >= MOST_AT_ONCE;
  return (
    <section
      aria-label="Chosen files"
      className="@container sticky bottom-0 z-1 shrink-0 border-t bg-background px-edge py-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
        <div className="flex flex-wrap items-center gap-x-2">
          <p role="status" className="font-medium">
            {count(files.length, "file")} chosen
          </p>
          <Button variant="ghost" size="compact" onClick={onClear}>
            Clear
          </Button>
          {onAll && (
            <Button variant="ghost" size="compact" aria-disabled={full} onClick={() => !full && onAll()}>
              Choose all on this page
            </Button>
          )}
        </div>
        <div className="flex flex-wrap gap-2">{children}</div>
      </div>
    </section>
  );
}

const Asked = ({ children }) => (
  <section
    aria-label="Chosen files"
    className="@container sticky bottom-0 z-1 shrink-0 border-t bg-background px-edge py-4"
  >
    {children}
  </section>
);

export function ChosenBar({ files, ...bar }) {
  const { base, tree, may } = useMedia();
  const { asking, ask, close, run } = useBulk(files);
  const [folder, setFolder] = useState("");
  const [tags, setTags] = useState("");
  const [removes, setRemoves] = useState("add_tags");
  const words = count(files.length, "file");
  const bytes = files.reduce((sum, file) => sum + file.bytes, 0);

  if (asking === "move") {
    const name = tree.folders.find(({ id }) => id === folder)?.name;
    return (
      <Asked>
        <Question
          tone="primary"
          title={`Move ${words}`}
          text="Addresses and entries stay the same."
          yes="Move"
          working="Moving..."
          onNo={close}
          onYes={() =>
            run("move", { folder: folder || undefined }, (moved, many) =>
              name ? `${moved} ${are(many)} moved to ${name}.` : `${moved} ${are(many)} in no folder now.`,
            )
          }
        >
          <Select
            label="To"
            name="move-to"
            value={folder}
            onChange={({ target }) => setFolder(target.value)}
            options={[["", "No folder"], ...folderOptions(tree.folders)]}
          />
        </Question>
      </Asked>
    );
  }
  if (asking === "tags") {
    const adds = removes === "add_tags";
    return (
      <Asked>
        <Question
          tone="primary"
          title={`Tags of ${words}`}
          text="Tags are only for finding files. Websites do not get them."
          yes={adds ? "Add tags" : "Remove tags"}
          working="Saving..."
          onNo={close}
          onYes={() =>
            run(
              removes,
              {
                tags: tags
                  .split(",")
                  .map((tag) => tag.trim())
                  .filter(Boolean),
              },
              (changed, many) => `${changed} ${many === 1 ? "has" : "have"} ${adds ? "the new tags" : "fewer tags"}.`,
            )
          }
        >
          <div className="grid gap-4 @lg:grid-cols-2">
            <Select
              label="What to do"
              name="tags-do"
              value={removes}
              onChange={({ target }) => setRemoves(target.value)}
              options={[
                ["add_tags", "Add these tags"],
                ["remove_tags", "Remove these tags"],
              ]}
            />
            <Field
              label="Tags, with commas"
              name="tags-names"
              list="known-tags"
              value={tags}
              onChange={({ target }) => setTags(target.value)}
            />
            <datalist id="known-tags">
              {tree.tags.map(({ name }) => (
                <option key={name} value={name} />
              ))}
            </datalist>
          </div>
        </Question>
      </Asked>
    );
  }
  if (asking === "trash") {
    return (
      <Asked>
        <Question
          title={`Move ${words} to the trash?`}
          text="They stay there for 30 days. Public addresses stop working at once. Files that an entry shows stay here."
          yes="Move to trash"
          working="Moving..."
          onNo={close}
          onYes={() => run("trash", {}, (gone, many) => `${gone} ${are(many)} in the trash.`)}
        />
      </Asked>
    );
  }
  return (
    <Bar files={files} {...bar}>
      {may("media.edit") && (
        <>
          <Button size="compact" onClick={(event) => ask("move", event)}>
            <FolderSimpleIcon size={16} aria-hidden="true" />
            Move
          </Button>
          <Button size="compact" onClick={(event) => ask("tags", event)}>
            <TagIcon size={16} aria-hidden="true" />
            Tags
          </Button>
        </>
      )}
      {bytes <= LARGEST_ZIP ? (
        <Button asChild size="compact">
          <a
            href={zipAt(
              base,
              files.map(({ id }) => id),
            )}
            download
          >
            <DownloadSimpleIcon size={16} aria-hidden="true" />
            Download
          </a>
        </Button>
      ) : (
        <p className="self-center text-sm text-muted">More than 2 GB cannot be downloaded together.</p>
      )}
      {may("media.delete") && (
        <Button size="compact" variant="danger" onClick={(event) => ask("trash", event)}>
          <TrashIcon size={16} aria-hidden="true" />
          Move to trash
        </Button>
      )}
    </Bar>
  );
}
