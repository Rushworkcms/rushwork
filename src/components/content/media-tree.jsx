"use client";

import { useId, useRef, useState } from "react";
import Link from "next/link";
import { usePathname, useSearchParams } from "next/navigation";
import {
  CaretRightIcon,
  FileTextIcon,
  FilmStripIcon,
  FolderOpenIcon,
  FolderSimpleIcon,
  ImageIcon,
  ImagesIcon,
  MusicNotesIcon,
  TrashIcon,
  TrayIcon,
} from "@phosphor-icons/react";

import { useMedia } from "@/components/content/media-space";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";
import { inOrder, listAt, MEDIA_KINDS, pathOf } from "@/lib/media";

/** What is dragged: files of this page, and never something from another program. */
export const DRAGGED = "application/x-rushwork-files";
let dragged = [];
export const drag = (files) => (dragged = files);

const ROW =
  "group flex h-8 items-center gap-2 rounded-md pr-2 text-muted hover:text-foreground aria-[current=page]:bg-subtle aria-[current=page]:font-medium aria-[current=page]:text-foreground max-lg:h-11 pointer-coarse:h-11";
const KINDS = { image: ImageIcon, video: FilmStripIcon, audio: MusicNotesIcon, file: FileTextIcon };

const Count = ({ children }) => (
  <span className="ml-auto pl-2 text-xs tabular-nums">
    {children}
    <span className="sr-only"> {children === 1 ? "file" : "files"}</span>
  </span>
);

/** Takes files that are dropped on it. `over` is true while they are held above it. */
function useDrop(onFiles) {
  const [over, setOver] = useState(false);
  if (!onFiles) return [false, {}];
  const holds = (event) => event.dataTransfer.types.includes(DRAGGED);
  return [
    over,
    {
      onDragOver: (event) => {
        if (!holds(event)) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        setOver(true);
      },
      onDragLeave: () => setOver(false),
      onDrop: (event) => {
        if (!holds(event)) return;
        event.preventDefault();
        setOver(false);
        onFiles(dragged);
      },
    },
  ];
}

function Place({ href, current, icon: Icon, name, files, onChoose, onFiles }) {
  const [over, drop] = useDrop(onFiles);
  return (
    <li>
      <Link
        href={href}
        onClick={onChoose}
        aria-current={current ? "page" : undefined}
        className={cn(ROW, "pl-3", over && "bg-selected text-foreground")}
        {...drop}
      >
        <Icon size={16} className="shrink-0" aria-hidden="true" />
        {name}
        <Count>{files}</Count>
      </Link>
    </li>
  );
}

function Folder({ folder, href, current, open, focusable, place, onChoose, onToggle, onFiles }) {
  const [over, drop] = useDrop(onFiles);
  const Icon = open && folder.inside ? FolderOpenIcon : FolderSimpleIcon;
  return (
    <li role="none">
      <Link
        role="treeitem"
        href={href}
        onClick={onChoose}
        tabIndex={focusable ? 0 : -1}
        data-folder={folder.id}
        aria-level={folder.depth + 1}
        aria-posinset={place.number}
        aria-setsize={place.of}
        aria-expanded={folder.inside ? open : undefined}
        aria-current={current ? "page" : undefined}
        className={cn(ROW, "relative", over && "bg-selected text-foreground")}
        {...drop}
      >
        {/* One line for each level above, so it is seen what belongs together. */}
        {Array.from({ length: folder.depth }, (_, level) => (
          <span key={level} aria-hidden="true" className="-mr-2 ml-[19px] h-full w-0 shrink-0 border-l" />
        ))}
        <span
          aria-hidden="true"
          onClick={(event) => {
            if (!folder.inside) return;
            event.preventDefault();
            event.stopPropagation();
            onToggle();
          }}
          className={cn(
            "-mr-2 grid h-full w-7 shrink-0 place-items-center max-lg:w-11 pointer-coarse:w-11",
            folder.depth > 0 && "ml-2",
          )}
        >
          {folder.inside > 0 && (
            <CaretRightIcon size={12} className={cn("transition-transform duration-[120ms]", open && "rotate-90")} />
          )}
        </span>
        <Icon size={16} className="shrink-0" aria-hidden="true" />
        <span className="truncate" title={folder.name}>
          {folder.name}
        </span>
        <Count>{folder.files}</Count>
      </Link>
    </li>
  );
}

/** Folders as a tree with one stop for the Tab key: https://www.w3.org/WAI/ARIA/apg/patterns/treeview/ */
function Folders({ folders, here, hrefOf, onChoose, onMove }) {
  const heading = useId();
  const box = useRef(null);
  const [open, setOpen] = useState(() => new Set(pathOf(folders, here).map(({ id }) => id)));
  const [focus, setFocus] = useState(here);
  const [seen, setSeen] = useState(here);
  // Another folder opens the branches that lead to it and closes none.
  if (seen !== here) {
    setSeen(here);
    setFocus(here);
    setOpen(new Set([...open, ...pathOf(folders, here).map(({ id }) => id)]));
  }
  const all = inOrder(folders);
  const shown = all.filter(({ parent }) => pathOf(folders, parent).every(({ id }) => open.has(id)));
  const first = shown.some(({ id }) => id === focus) ? focus : shown[0]?.id;

  function toggle(id, value = !open.has(id)) {
    const next = new Set(open);
    if (value) next.add(id);
    else next.delete(id);
    setOpen(next);
  }
  function go(id) {
    if (!id) return;
    setFocus(id);
    box.current.querySelector(`[data-folder="${id}"]`)?.focus();
  }

  function press(event) {
    const id = event.target.dataset.folder;
    const at = shown.findIndex((folder) => folder.id === id);
    const folder = shown[at];
    if (!folder || event.ctrlKey || event.metaKey || event.altKey) return;
    const isOpen = open.has(id);
    const keys = {
      ArrowDown: () => go(shown[at + 1]?.id),
      ArrowUp: () => go(shown[at - 1]?.id),
      Home: () => go(shown[0].id),
      End: () => go(shown.at(-1).id),
      ArrowRight: () => folder.inside && (isOpen ? go(shown[at + 1].id) : toggle(id, true)),
      ArrowLeft: () => (folder.inside && isOpen ? toggle(id, false) : go(folder.parent)),
      " ": () => event.target.click(),
    };
    const letter = event.key.length === 1 && event.key !== " " && event.key.toLowerCase();
    if (Object.hasOwn(keys, event.key)) keys[event.key]();
    else if (letter) {
      const later = [...shown.slice(at + 1), ...shown.slice(0, at)];
      go(later.find(({ name }) => name.toLowerCase().startsWith(letter))?.id);
    } else return;
    event.preventDefault();
  }

  return (
    <div>
      <h2 id={heading} className="px-3 pt-4 pb-1.5 text-xs text-muted">
        Folders
      </h2>
      {all.length ? (
        <ul ref={box} role="tree" aria-labelledby={heading} onKeyDown={press}>
          {shown.map((folder) => {
            const beside = all.filter(({ parent }) => parent === folder.parent);
            return (
              <Folder
                key={folder.id}
                folder={folder}
                href={hrefOf(folder.id)}
                current={folder.id === here}
                open={open.has(folder.id)}
                focusable={folder.id === first}
                place={{ number: beside.indexOf(folder) + 1, of: beside.length }}
                onChoose={onChoose}
                onToggle={() => toggle(folder.id)}
                onFiles={onMove && ((files) => onMove(folder, files))}
              />
            );
          })}
        </ul>
      ) : (
        <p className="px-3 text-sm text-muted">No folder is here yet.</p>
      )}
    </div>
  );
}

export function MediaTree({ onMove, shown }) {
  const { base, tree, setShowsTree } = useMedia();
  const { counts, folders } = tree;
  const path = usePathname();
  const params = useSearchParams();
  const folder = path.startsWith(`${base}/media/folders/`) ? path.split("/").at(-1) : params.get("folder");
  const trash = path === `${base}/media/trash` || params.get("trash") === "true";
  const inside = Boolean(folder) || trash;
  const kind = inside ? null : params.get("kinds");
  const unfiled = !inside && params.get("unfiled") === "true";
  const onChoose = () => setShowsTree(false);
  const at = (filters) => listAt(base, filters);

  return (
    <nav
      aria-label="Folders and kinds"
      className={cn("px-2 py-5 lg:min-h-0 lg:overflow-y-auto", !shown && "max-lg:hidden")}
    >
      <div className="flex items-center justify-between gap-4 px-2 pb-4 lg:hidden">
        <h1 className="text-2xl leading-[1.2] font-semibold tracking-[-0.01em]">Folders</h1>
        <Button onClick={() => setShowsTree(false)}>Show files</Button>
      </div>
      <ul>
        <Place
          href={at()}
          current={!inside && !kind && !unfiled}
          icon={ImagesIcon}
          name="All files"
          files={counts.all}
          onChoose={onChoose}
        />
        {Object.entries(MEDIA_KINDS).map(([name, [, words]]) => (
          <Place
            key={name}
            href={at({ kinds: name })}
            current={kind === name && !unfiled}
            icon={KINDS[name]}
            name={words}
            files={counts[name]}
            onChoose={onChoose}
          />
        ))}
        <Place
          href={at({ unfiled: true })}
          current={unfiled}
          icon={TrayIcon}
          name="Not in a folder"
          files={counts.unfiled}
          onChoose={onChoose}
          onFiles={onMove && ((files) => onMove(null, files))}
        />
      </ul>
      <Folders
        folders={folders}
        here={folder}
        hrefOf={(id) => at({ folder: id })}
        onChoose={onChoose}
        onMove={onMove}
      />
      <ul className="mx-3 mt-4 border-t pt-4 [&>li]:-mx-3">
        <Place
          href={`${base}/media/trash`}
          current={trash}
          icon={TrashIcon}
          name="Trash"
          files={counts.trash}
          onChoose={onChoose}
        />
      </ul>
    </nav>
  );
}
