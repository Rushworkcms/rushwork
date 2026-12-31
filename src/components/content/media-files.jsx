"use client";

import { useState } from "react";
import Link from "next/link";
import {
  FolderPlusIcon,
  FolderSimpleIcon,
  GlobeIcon,
  ListBulletsIcon,
  LockSimpleIcon,
  SquaresFourIcon,
  UploadSimpleIcon,
} from "@phosphor-icons/react";

import { ChosenBar } from "@/components/content/media-chosen";
import { MediaPicture, MediaTile } from "@/components/content/media-picture";
import { useKeptPlace, useMedia, useMediaQuestions } from "@/components/content/media-space";
import { drag, DRAGGED } from "@/components/content/media-tree";
import { NoStorage, UploadButton, UploadList } from "@/components/content/uploads";
import { PageTitle } from "@/components/layout/beside";
import { News } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Field } from "@/components/ui/field";
import { Question } from "@/components/ui/question";
import { RowName } from "@/components/ui/row-actions";
import { RowMenu } from "@/components/ui/row-menu";
import { Select } from "@/components/ui/select";
import { TextLink } from "@/components/ui/text-link";
import { Filter, SearchField, Toolbar } from "@/components/ui/toolbar";
import { When } from "@/components/ui/when";
import { cn } from "@/lib/cn";
import { count } from "@/lib/count";
import {
  factsOf,
  fileAt,
  folderOptions,
  lengthText,
  listAt,
  MEDIA_KINDS,
  MOST_AT_ONCE,
  pathOf,
  sizeText,
  SORTS,
} from "@/lib/media";

const FOLDER_PROBLEMS = {
  name: {
    required: "Type a name for the folder.",
    too_long: "Use at most 80 characters.",
    invalid_name: "This name has characters that cannot be shown. Type it by hand instead of pasting it.",
    taken: "A folder beside it has this name already.",
  },
  parent: {
    unknown: "The other folder is no longer there. Reload the page.",
    inside_itself: "A folder cannot go into itself.",
    too_deep: "Folders can lie at most 8 deep.",
  },
};
const folderProblem = ({ code, fields }) => {
  const [[name, problem] = []] = Object.entries(fields ?? {});
  if (code === "too_many_folders") return "This project has 500 folders, and more are not possible.";
  if (code === "same_name_above")
    return "A folder in here has the same name as one above it. Rename one of them first.";
  return FOLDER_PROBLEMS[name]?.[problem];
};

/** Private or public, as a shape and a word. */
export function Openness({ visibility, className }) {
  const isPublic = visibility === "public";
  const Icon = isPublic ? GlobeIcon : LockSimpleIcon;
  return (
    <span className={cn("flex items-center gap-1.5", className)}>
      <Icon size={14} className="shrink-0 text-muted" aria-hidden="true" />
      {isPublic ? "Public" : "Private"}
    </span>
  );
}

function Path({ base, folders, folder }) {
  if (!folder) return null;
  const above = pathOf(folders, folder.parent);
  return (
    <nav aria-label="Folders above" className="flex flex-wrap items-center gap-x-1.5 pb-1 text-sm text-muted">
      <TextLink href={listAt(base)}>All files</TextLink>
      {above.map(({ id, name }) => (
        <span key={id} className="contents">
          <span aria-hidden="true">/</span>
          <TextLink href={listAt(base, { folder: id })} className="wrap-anywhere">
            {name}
          </TextLink>
        </span>
      ))}
    </nav>
  );
}

/** The name of a new folder, or the new name and place of this one. */
function FolderQuestion({ folder, parent, folders, onNo, onSave }) {
  const [name, setName] = useState(folder?.name ?? "");
  const [place, setPlace] = useState(folder ? (folder.parent ?? "") : (parent?.id ?? ""));
  return (
    <Question
      tone="primary"
      title={folder ? "Rename or move this folder" : "New folder"}
      text={folder ? "Its files and addresses stay the same." : "Folders are only for the people in this project."}
      yes={folder ? "Save folder" : "Create folder"}
      working="Saving..."
      onNo={onNo}
      onYes={() => onSave({ name, parent: place || undefined })}
    >
      <div className="grid gap-4 @lg:grid-cols-2">
        <Field label="Name" name="folder-name" value={name} onChange={({ target }) => setName(target.value)} />
        <Select
          label="Inside of"
          name="folder-parent"
          value={place}
          onChange={({ target }) => setPlace(target.value)}
          options={[["", "No folder"], ...folderOptions(folders, folder?.id)]}
        />
      </div>
    </Question>
  );
}

function ViewSwitch() {
  const { view, chooseView } = useMedia();
  return (
    <div role="group" aria-label="View" className="ml-auto flex gap-1">
      {[
        ["grid", "Pictures", SquaresFourIcon],
        ["list", "List", ListBulletsIcon],
      ].map(([name, words, Icon]) => (
        <Button
          key={name}
          variant="ghost"
          size="icon"
          aria-label={words}
          aria-pressed={view === name}
          className="aria-pressed:bg-selected aria-pressed:text-foreground"
          onClick={() => chooseView(name)}
        >
          <Icon size={18} aria-hidden="true" />
        </Button>
      ))}
    </div>
  );
}

function Filters({ base, place, tags, folder, besideSwitch }) {
  const { folder: _, after: __, unfiled, ...filters } = place;
  return (
    <Toolbar at={(values) => listAt(base, { folder: folder?.id, unfiled, ...values })}>
      <SearchField
        label={folder ? "Search this folder" : "Search names"}
        name="q"
        defaultValue={filters.q ?? ""}
        // On a phone the switch of the view stands at the end of this line.
        className={besideSwitch && "max-sm:mr-[100px] max-sm:basis-[calc(100%-100px)]"}
      />
      <Filter
        label="Kind"
        name="kinds"
        value={filters.kinds}
        options={[["", "Every kind"], ...Object.entries(MEDIA_KINDS).map(([kind, [, name]]) => [kind, name])]}
      />
      {(tags.length > 0 || filters.tag) && (
        <Filter
          label="Tag"
          name="tag"
          value={filters.tag}
          options={[
            ["", "Every tag"],
            ...tags.map(({ name }) => [name, name]),
            // A tag from the address that no file has any more.
            ...(filters.tag && !tags.some(({ name }) => name === filters.tag) ? [[filters.tag, filters.tag]] : []),
          ]}
        />
      )}
      <Filter
        label="Who can open them"
        name="visibility"
        value={filters.visibility}
        options={[
          ["", "Public and private"],
          ["public", "Public"],
          ["private", "Private"],
        ]}
      />
      <Filter
        label="Order"
        name="sort"
        value={filters.sort}
        options={Object.entries(SORTS).map(([value, name]) => [value === "newest" ? "" : value, name])}
      />
    </Toolbar>
  );
}

/** The mark of the product with one strand that is not there yet. */
const Unfinished = () => (
  <svg width="64" height="64" viewBox="0 0 64 64" aria-hidden="true" fill="none" strokeWidth="4">
    <g transform="rotate(45 32 32)">
      <path className="stroke-control" d="M47.5 22H48A10 10 0 0 1 48 42H27.5" />
      <path className="stroke-control" d="M16.5 42H16A10 10 0 0 1 16 22H36.5" />
      <path className="stroke-control" d="M22 27.5V48A10 10 0 0 0 42 48V47.5" />
      <path className="stroke-brand" strokeDasharray="4 3" d="M42 36.5V16A10 10 0 0 0 22 16V16.5" />
    </g>
  </svg>
);

function Nothing({ base, place, folder, mayUpload, onFiles }) {
  const { q, kinds, tag, visibility, after, unfiled } = place;
  if (after || q || kinds || tag || visibility) {
    let text = "No file here fits these filters.";
    if (after) text = "There is nothing after this.";
    else if (q) text = `No name ${folder ? "in this folder " : ""}has "${q}" in it.`;
    return (
      <p className="flex flex-wrap items-center gap-3 px-edge py-6 text-muted">
        <span className="wrap-anywhere">{text}</span>
        {q && folder && <TextLink href={listAt(base, { q })}>Search every folder</TextLink>}
        <TextLink href={listAt(base, { folder: folder?.id })}>
          {folder ? "Show the whole folder" : "Show every file"}
        </TextLink>
      </p>
    );
  }
  if (unfiled) return <p className="px-edge py-6 text-muted">Every file is in a folder.</p>;
  return (
    <div className="flex max-w-[560px] flex-col items-start gap-4 px-edge py-10">
      <Unfinished />
      <div className="flex flex-col gap-1">
        <h2 className="text-lg font-medium">No file is here yet</h2>
        <p className="text-muted">
          {mayUpload
            ? "Drop pictures, videos, sound or documents anywhere on this page, or choose them. Only people in this project can open a new file until something with it is published."
            : "Files appear here once somebody uploads them."}
        </p>
      </div>
      {mayUpload && (
        <UploadButton onFiles={onFiles}>
          <UploadSimpleIcon size={16} aria-hidden="true" />
          Choose files
        </UploadButton>
      )}
    </div>
  );
}

/** A box to choose a file. With Shift, everything between it and the last one is chosen too. */
function Choose({ file, checked, onChoose, className }) {
  return (
    <label className={cn("grid size-9 cursor-pointer place-items-center pointer-coarse:size-11", className)}>
      <input
        type="checkbox"
        aria-label={`Choose ${file.name}`}
        checked={checked}
        onChange={({ target, nativeEvent }) => onChoose(file, target.checked, nativeEvent.shiftKey)}
        className="size-5 accent-foreground"
      />
    </label>
  );
}

const rowDrag = (files) => ({
  draggable: true,
  onDragStart: (event) => {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData(DRAGGED, String(files.length));
    drag(files);
  },
});

function Grid({ files, hrefOf, open, isChosen, onChoose, dragOf }) {
  return (
    <ul
      aria-label="Files"
      className="grid grid-cols-2 gap-x-4 gap-y-6 px-edge py-5 @xl:grid-cols-3 @3xl:grid-cols-4 @3xl:gap-x-6 @5xl:grid-cols-5 @7xl:grid-cols-6"
    >
      {files.map((file) => {
        const checked = isChosen(file.id);
        return (
          <li
            key={file.id}
            {...dragOf(file)}
            className={cn(
              "relative -m-2 rounded-md p-2 hover:bg-subtle",
              file.id === open && "beside:bg-subtle",
              checked && "bg-selected hover:bg-selected",
            )}
          >
            <Link
              href={hrefOf(file.id)}
              data-file={file.id}
              aria-current={file.id === open ? "page" : undefined}
              // The list keeps its place, see `useKeptPlace`.
              scroll={false}
              draggable={false}
              className="block rounded-md"
            >
              <MediaTile media={file} />
              <span className="mt-2 block truncate font-medium" title={file.name}>
                {file.name}
              </span>
              <span className={cn("block text-sm", !checked && "text-muted")}>{factsOf(file)}</span>
              <Openness visibility={file.visibility} className={cn("text-sm", !checked && "text-muted")} />
            </Link>
            {onChoose && <Choose file={file} checked={checked} onChoose={onChoose} className="absolute top-2 left-2" />}
          </li>
        );
      })}
    </ul>
  );
}

const COLUMNS = [
  { name: "Name", width: "w-[42%] @max-3xl:w-auto" },
  { name: "Kind", wide: true },
  { name: "Size", wide: true },
  { name: "Who can open it", wide: true },
  { name: "Uploaded", wide: true },
];

function Rows({ files, hrefOf, open, isChosen, onChoose, dragOf }) {
  return (
    <DataTable
      label="Files"
      columns={COLUMNS}
      rows={files.map((file) => ({
        id: file.id,
        open: file.id === open,
        chosen: isChosen(file.id),
        props: dragOf(file),
        cells: [
          <div key="name" className="flex items-center gap-2">
            {onChoose && (
              <Choose file={file} checked={isChosen(file.id)} onChoose={onChoose} className="-ml-2 shrink-0" />
            )}
            <MediaPicture media={file} />
            <RowName
              href={hrefOf(file.id)}
              open={file.id === open}
              name={file.name}
              link={{ "data-file": file.id, scroll: false }}
            >
              <NarrowOnly>
                {factsOf(file)}, {file.visibility}
              </NarrowOnly>
            </RowName>
          </div>,
          MEDIA_KINDS[file.kind][0],
          <span key="size">
            {sizeText(file.bytes)}
            {(file.width || file.seconds) && (
              <span className="block text-sm">
                {file.seconds ? lengthText(file.seconds) : `${file.width} by ${file.height}`}
              </span>
            )}
          </span>,
          <Openness key="open" visibility={file.visibility} />,
          <span key="uploaded">
            <When at={file.uploaded_at} />
            {file.uploaded_by && <span className="block text-sm wrap-anywhere">{file.uploaded_by}</span>}
          </span>,
        ],
      }))}
    />
  );
}

const titleOf = ({ unfiled, kinds }, folder) => {
  if (folder) return folder.name;
  if (unfiled) return "Not in a folder";
  return MEDIA_KINDS[kinds]?.[1];
};

/** `place` is what the address asks for, and `open` the file whose details stand beside the list. */
export function MediaFiles({ list, place, open }) {
  const { base, tree, may, active, view, chosen, setChosen, news, setNews, uploads, setShowsTree } = useMedia();
  const { ask, asking, close, act, router } = useMediaQuestions();
  const [over, setOver] = useState(false);
  const [last, setLast] = useState(null);
  const { media, more, most_bytes: mostBytes } = list;
  const folder = place.folder && tree.folders.find(({ id }) => id === place.folder);
  const here = listAt(base, place);
  const kept = useKeptPlace(here);
  // What was chosen elsewhere is not seen here, so no action may take it along.
  const { after: _, ...scope } = place;
  const scopeAt = listAt(base, scope);
  const files = chosen.place === scopeAt ? chosen.files : [];
  const isChosen = (id) => files.some((file) => file.id === id);
  const choose = (next) => setChosen({ place: scopeAt, files: next.slice(0, MOST_AT_ONCE) });
  const mayChoose = may("media.edit") || may("media.delete") || may("content.read");

  function chooseOne(file, on, range) {
    const from = range && last ? media.findIndex(({ id }) => id === last) : -1;
    const to = media.indexOf(file);
    const between = from < 0 ? [file] : media.slice(Math.min(from, to), Math.max(from, to) + 1);
    const others = files.filter(({ id }) => !between.some((one) => one.id === id));
    choose(on ? [...others, ...between] : others);
    setLast(file.id);
  }

  const mayUpload = may("media.upload") && Boolean(mostBytes);
  const start = (added) => uploads.start(added, { mostBytes, folder: folder?.id });
  const holdsFiles = (event) => mayUpload && event.dataTransfer.types.includes("Files");
  const mayDrag = may("media.edit");
  const dragOf = (file) => (mayDrag ? rowDrag(isChosen(file.id) ? files : [file]) : {});
  const shown = {
    files: media,
    hrefOf: (id) => fileAt(base, id, place),
    open,
    isChosen,
    onChoose: mayChoose ? chooseOne : undefined,
    dragOf,
  };

  const saveFolder = (method, path, body, text) =>
    act(method, path, { body, explain: folderProblem, done: () => void setNews(text) });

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
      className={cn("flex min-h-0 flex-1 flex-col", over && "bg-subtle")}
    >
      {!open && <News news={news} />}
      <div className="flex flex-wrap items-end justify-between gap-4 px-edge pt-5 pb-4">
        <div className="min-w-0">
          <Path base={base} folders={tree.folders} folder={folder} />
          <PageTitle>{titleOf(place, folder) ?? "Media"}</PageTitle>
          {over && <p className="text-muted">{`Let go to upload${folder ? ` to ${folder.name}` : ""}.`}</p>}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button size="compact" className="lg:hidden" onClick={() => setShowsTree(true)}>
            <FolderSimpleIcon size={16} aria-hidden="true" />
            Folders
          </Button>
          {may("media.edit") && (
            <Button size="compact" onClick={(event) => ask("new-folder", event)}>
              <FolderPlusIcon size={16} aria-hidden="true" />
              New folder
            </Button>
          )}
          {mayUpload && (
            <UploadButton variant="primary" size="compact" onFiles={start}>
              <UploadSimpleIcon size={16} aria-hidden="true" />
              Upload files
            </UploadButton>
          )}
          {folder && may("media.edit") && (
            <RowMenu
              label={`More for ${folder.name}`}
              links={[]}
              questions={[
                { name: "Rename or move", ask: (event) => ask("folder", event) },
                { name: "Delete folder", danger: true, ask: (event) => ask("delete-folder", event) },
              ]}
            />
          )}
        </div>
      </div>
      {active && may("media.upload") && !mostBytes && (
        <p className="px-edge pb-5">
          <NoStorage />
        </p>
      )}
      {asking && (
        <div className="@container border-t px-edge py-4">
          {asking === "delete-folder" ? (
            <Question
              title={`Delete the folder ${folder.name}?`}
              text={`No file is lost. What is in it moves to ${folder.parent ? pathOf(tree.folders, folder.parent).at(-1).name : "the top"}.`}
              yes="Delete folder"
              working="Deleting..."
              onNo={close}
              onYes={() =>
                act("DELETE", `${base}/media/folders/${folder.id}`, {
                  explain: folderProblem,
                  done: () => {
                    const above = listAt(base, { folder: folder.parent });
                    setNews(`The folder ${folder.name} is deleted.`, above);
                    router.replace(above);
                  },
                })
              }
            />
          ) : (
            <FolderQuestion
              key={asking}
              folder={asking === "folder" ? folder : undefined}
              parent={folder}
              folders={tree.folders}
              onNo={close}
              onSave={(body) =>
                asking === "folder"
                  ? saveFolder("PATCH", `${base}/media/folders/${folder.id}`, body, "The folder is saved.")
                  : saveFolder("POST", `${base}/media/folders`, body, `The folder ${body.name.trim()} is created.`)
              }
            />
          )}
        </div>
      )}
      <div className="relative flex items-start">
        <div className="min-w-0 flex-1">
          <Filters key={here} {...{ base, place, folder }} tags={tree.tags} besideSwitch={media.length > 0} />
        </div>
        {media.length > 0 && (
          <div className="pr-edge pb-5 max-sm:absolute max-sm:top-0 max-sm:right-0">
            <ViewSwitch />
          </div>
        )}
      </div>
      <UploadList {...uploads} className="border-t lg:max-h-60 lg:shrink-0 lg:overflow-y-auto" rowClassName="px-edge" />
      <div {...kept} data-scrolls className="min-h-0 flex-1 border-t lg:overflow-y-auto">
        {media.length ? (
          view === "list" ? (
            <Rows {...shown} />
          ) : (
            <Grid {...shown} />
          )
        ) : (
          <Nothing base={base} place={place} folder={folder} mayUpload={mayUpload} onFiles={start} />
        )}
        {(more || place.after) && (
          <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge pb-5">
            {place.after && (
              <Button asChild size="compact">
                <Link href={scopeAt}>First page</Link>
              </Button>
            )}
            {more && (
              <Button asChild size="compact">
                <Link href={listAt(base, { ...place, after: media.at(-1).id })}>Next page</Link>
              </Button>
            )}
          </nav>
        )}
      </div>
      {files.length > 0 && (
        <ChosenBar
          files={files}
          onClear={() => choose([])}
          onAll={() => choose([...files, ...media.filter(({ id }) => !isChosen(id))])}
          all={media.every(({ id }) => isChosen(id))}
        />
      )}
    </div>
  );
}

/** At the right of the list while no file is open: the folder, or what is chosen. */
export function AboutPlace({ place, list }) {
  const { base, tree, chosen } = useMedia();
  const { after: _, ...scope } = place;
  const files = chosen.place === listAt(base, scope) ? chosen.files : [];
  if (files.length) {
    const kinds = Object.entries(MEDIA_KINDS).flatMap(([kind, [one, many]]) => {
      const number = files.filter((file) => file.kind === kind).length;
      return number ? [`${number} ${(number === 1 ? one : many).toLowerCase()}`] : [];
    });
    const open = files.filter(({ visibility }) => visibility === "public").length;
    return (
      <aside aria-label="Chosen files" className="flex flex-col gap-4 px-edge py-5">
        <h2 className="text-lg font-medium">{files.length === 1 ? files[0].name : `${files.length} files`}</h2>
        <dl className="grid grid-cols-[88px_minmax(0,1fr)] gap-y-2">
          <dt className="text-muted">Size</dt>
          <dd>
            {sizeText(files.reduce((sum, { bytes }) => sum + bytes, 0))}
            {files.length > 1 && " together"}
          </dd>
          <dt className="text-muted">Kinds</dt>
          <dd>{kinds.join(", ")}</dd>
          <dt className="text-muted">Address</dt>
          <dd>
            {[open && `${open} public`, files.length - open && `${files.length - open} private`]
              .filter(Boolean)
              .join(", ")}
          </dd>
        </dl>
        <p className="text-muted">Actions for {files.length > 1 ? "all of them" : "it"} are below the files.</p>
      </aside>
    );
  }
  const folder = tree.folders.find(({ id }) => id === place.folder);
  const inside = folder ? tree.folders.filter(({ parent }) => parent === folder.id).length : 0;
  const sentence = folder
    ? `${folder.files === 1 ? "1 file" : `${folder.files} files`}${inside ? ` and ${inside === 1 ? "1 folder" : `${inside} folders`}` : ""}.`
    : `${count(tree.counts[place.unfiled ? "unfiled" : (place.kinds ?? "all")], "file")} in this project.`;
  return (
    <aside aria-label="About this place" className="flex flex-col gap-4 px-edge py-5">
      <h2 className="text-lg font-medium wrap-anywhere">{titleOf(place, folder) ?? "All files"}</h2>
      <p className="text-muted">
        {sentence} {list.media.length > 0 && "Open a file to see its details here."}
      </p>
      {!folder && (
        <p className="text-muted">
          A private file can be opened only by people in this project. It becomes public when something with it is
          published.
        </p>
      )}
    </aside>
  );
}
