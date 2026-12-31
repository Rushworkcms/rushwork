"use client";

import { createContext, useContext, useEffect, useRef, useState } from "react";
import { usePathname, useRouter, useSearchParams } from "next/navigation";

import { MediaTree } from "@/components/content/media-tree";
import { useUploads } from "@/components/content/uploads";
import { Side } from "@/components/layout/beside";
import { send } from "@/lib/api-client";
import { cn } from "@/lib/cn";
import { count } from "@/lib/count";
import { generalProblem } from "@/lib/problems";
import { useQuestions } from "@/lib/questions";

const Space = createContext(null);

/** What stays while a person goes from folder to folder: uploads, chosen files, the view and the open branches. */
export const useMedia = () => useContext(Space);

/** `useQuestions` for this workspace. A new question takes the place of the last message. */
export function useMediaQuestions() {
  const { setNews } = useMedia();
  const questions = useQuestions();
  function ask(id, event) {
    setNews(null);
    questions.ask(id, event);
  }
  return { ...questions, ask };
}

/** An address in one spelling, so that two can be compared. */
const spelled = (address) => {
  const { pathname, searchParams } = new URL(address, window.location.href);
  return `${pathname}?${searchParams}`;
};

const REFUSALS = {
  not_found: "is no longer there",
  in_use: "is shown by an entry",
  is_share_picture: "is the share picture of your websites",
  infected: "has a virus",
  too_many_tags: "has too many tags",
};

/** `done` is the sentence about what worked, for example `(files) => "2 files are in the trash."`. */
export function resultText({ done, refused }, files, text) {
  const nameOf = (id) => files.find((file) => file.id === id)?.name ?? "A file";
  const parts = done.length ? [text(count(done.length, "file"), done.length)] : [];
  if (refused.length > 3) parts.push(`${count(refused.length, "file")} could not be changed.`);
  else parts.push(...refused.map(({ id, problem }) => `${nameOf(id)} stays, because it ${REFUSALS[problem]}.`));
  return refused.length ? { tone: "warning", text: parts.join(" ") } : parts[0];
}

/** Folders at the left, and the page at the right. On a phone, one takes the place of the other. */
export function MediaSpace({ project, base, tree, view: startView, children }) {
  const router = useRouter();
  const [view, setView] = useState(startView);
  const [chosen, setChosen] = useState({ place: null, files: [] });
  const here = `${usePathname()}?${useSearchParams()}`;
  const [told, setTold] = useState(null);
  // A message belongs to one address. Above another folder or file it would be wrong.
  const news = told?.at === here ? told.news : null;
  /** `at` is where the person is sent next. Without it, the message stands on this page. */
  const setNews = (news, at = window.location.href) => setTold(news && { news, at: spelled(at) });
  const [showsTree, setShowsTree] = useState(false);
  const done = useRef(0);
  const uploads = useUploads({
    base,
    onReady: () => {
      done.current += 1;
      setNews(done.current === 1 ? "The file is uploaded." : `${done.current} files are uploaded.`);
      router.refresh();
    },
  });
  const active = project.state === "active";
  const may = (permission) => active && project.permissions.includes(permission);

  function chooseView(value) {
    document.cookie = `rushwork_media=${value}; path=/; max-age=31536000; samesite=lax`;
    setView(value);
  }

  function start(files, to) {
    done.current = 0;
    setNews(null);
    uploads.add(files, to);
  }

  /** For files that were dragged to a folder. The same as Move in the bar. */
  async function moveTo(folder, files) {
    const ids = files.map(({ id }) => id);
    const { data, error } = await send("POST", `${base}/media/bulk`, { action: "move", ids, folder: folder?.id });
    if (error) return setNews({ tone: "danger", text: generalProblem(error).text });
    const where = folder ? `moved to ${folder.name}` : "in no folder now";
    setNews(resultText(data, files, (words, many) => `${words} ${many === 1 ? "is" : "are"} ${where}.`));
    setChosen({ place: null, files: [] });
    router.refresh();
  }

  const value = {
    ...{ project, base, tree, may, active, view, chooseView, chosen, setChosen, news, setNews },
    ...{ uploads: { ...uploads, start }, showsTree, setShowsTree },
  };
  return (
    <Space value={value}>
      <div
        className={cn(
          "flex flex-1 flex-col in-data-[layout=centered]:mx-auto in-data-[layout=centered]:w-full in-data-[layout=centered]:max-w-[1440px]",
          "lg:grid lg:h-[calc(100dvh-56px)] lg:flex-none lg:grid-cols-[240px_minmax(0,1fr)] lg:in-data-[layout=centered]:grid-cols-[220px_minmax(0,1fr)]",
        )}
      >
        <MediaTree onMove={may("media.edit") ? moveTo : undefined} shown={showsTree} />
        <div className={cn("flex min-w-0 flex-1 flex-col lg:min-h-0 lg:border-l", showsTree && "max-lg:hidden")}>
          {children}
        </div>
      </div>
    </Space>
  );
}

const EDGE = "[--edge:16px] md:[--edge:28px]";

/**
 * The files, and beside them what is open. Below 1400px `details` are the whole page when `open`, and else they are not there.
 * Each side scrolls by itself from 1024px on.
 */
export function MediaColumns({ list, details, open = false }) {
  return (
    <div className="flex min-w-0 flex-1 flex-col lg:min-h-0 beside:grid beside:grid-cols-[minmax(0,1fr)_340px] beside:in-data-[layout=centered]:grid-cols-[minmax(0,1fr)_300px]">
      <div className={cn("@container flex min-w-0 flex-1 flex-col lg:min-h-0", EDGE, open && "max-[1399.98px]:hidden")}>
        <Side value="list">{list}</Side>
      </div>
      <div
        data-scrolls
        className={cn(
          "@container min-w-0 flex-1 [--edge:16px] md:max-[1399.98px]:[--edge:28px] lg:overflow-y-auto beside:border-l beside:[--edge:24px]",
          !open && "max-[1399.98px]:hidden",
        )}
      >
        <Side value={open ? "details" : null}>{details}</Side>
      </div>
    </div>
  );
}

// Where the list stood, so opening a file does not move it. Kept in memory only, so it is gone after a reload.
let stood = { place: null, top: 0, file: null };
let opened = false;

/** The list scrolls by itself from 1024px on, and with the whole page below that. */
const scrollerOf = (box) => (getComputedStyle(box).overflowY === "visible" ? document.scrollingElement : box);

/** A file that takes the place of the list starts at its top, not where the list stood. */
export function useStartAtTop() {
  const part = useRef(null);
  useEffect(() => {
    if (opened && part.current) scrollerOf(part.current.closest("[data-scrolls]")).scrollTop = 0;
    opened = false;
  }, []);
  return part;
}

/** Puts the list back to where it stood, and the focus on the file that was opened from it. */
export function useKeptPlace(place) {
  const box = useRef(null);
  useEffect(() => {
    const list = box.current;
    // Behind an open file below 1400px, the list is hidden and has no place of its own.
    if (!list?.getClientRects().length) return;
    const kept = stood;
    const same = kept.place === place;
    if (same) {
      scrollerOf(list).scrollTop = kept.top;
      const link = kept.file && list.querySelector(`[data-file="${kept.file}"]`);
      if (link && document.activeElement === document.body) link.focus({ preventScroll: true });
    }
    stood = { place, top: scrollerOf(list).scrollTop, file: same ? kept.file : null };
  }, [place]);
  return {
    ref: box,
    onScroll: ({ currentTarget }) => (stood.top = currentTarget.scrollTop),
    onClick: ({ target, currentTarget }) => {
      const file = target.closest("[data-file]")?.dataset.file ?? null;
      stood = { ...stood, top: scrollerOf(currentTarget).scrollTop, file };
      opened = Boolean(file);
    },
  };
}
