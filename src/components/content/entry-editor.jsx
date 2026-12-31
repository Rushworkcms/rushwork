"use client";

import { useMemo, useRef, useState } from "react";
import { useRouter } from "next/navigation";

import { Editing, Fields } from "@/components/content/fields";
import {
  at,
  LiveList,
  NotReleased,
  OfflineQuestion,
  PublishQuestion,
  publishedNews,
  timeProblem,
} from "@/components/content/publish";
import { entryTitle } from "@/components/content/reference";
import { AskReviewQuestion, PlannedList, planWords, ReviewPanel, ReviewQuestion } from "@/components/content/workflow";
import { News, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DotLoader } from "@/components/ui/dot-loader";
import { Facts } from "@/components/ui/facts";
import { Note } from "@/components/ui/note";
import { Question } from "@/components/ui/question";
import { TextLink } from "@/components/ui/text-link";
import { Day, When } from "@/components/ui/when";
import { get, send } from "@/lib/api-client";
import { readAt, trail, valueOf, writeAt } from "@/lib/document";
import { PLACES } from "@/lib/environments";
import { languageName } from "@/lib/languages";
import { useLeaving } from "@/lib/leaving";
import { mayPublishTo, mayRelease } from "@/lib/permissions";
import { leaveNews } from "@/lib/news";
import { generalProblem } from "@/lib/problems";
import { blocksOf } from "@/lib/rich-text";
import { useQuestions } from "@/lib/questions";
import { byKey, problemText } from "@/lib/shapes";
import { listed } from "@/lib/type-changes";
import { follow, refusedTexts, typePath, whatChanged, withEmptied } from "@/lib/types";

const same = (one, other) => JSON.stringify(one) === JSON.stringify(other);

// The server says these in words that fit here.
const SAID = ["changed_meanwhile", "main_language_first", "review_needed", "own_version", "entry_deleted"];

/** The rich text field that holds the block at the end of this path. */
const textAt = (type, parts) =>
  type.fields.find(({ key, shape }) => shape.kind === "rich_text" && key === parts.at(-2));

/** The name of the field with its way there, because it may be inside of a closed block, and what is wrong with it. */
function problemWords(types, type, document, problem) {
  const parts = problem.path.split("/");
  const inside = trail(types, type, document, parts.slice(0, -1));
  const holder = inside.at(-1)?.type ?? type;
  // The last part can also be a block of a rich text, which has a number and no name.
  const text = textAt(holder, parts);
  const field = text ?? holder.fields.find(({ key }) => key === parts.at(-1));
  const place = text && blocksOf(readAt(document, parts.slice(0, -1))).findIndex(({ id }) => id === parts.at(-1));
  const name = [...inside.map(({ name }) => name), field?.name ?? parts.at(-1), place >= 0 && `block ${place + 1}`]
    .filter(Boolean)
    .join(", ");
  return [name, problemText(problem, field?.shape.kind)];
}

/** `entry` is empty for a new one. `document` holds the values of `language`, and `number` its version. */
export function EntryEditor(props) {
  const { project, base, languages, entry, language, environments = [], start, uses } = props;
  // Types that were read after somebody changed them. The page of the server is older until it is drawn again.
  const [read, setRead] = useState(null);
  const newest = read?.find(({ id }) => id === props.type.id);
  const list = newest?.version > props.type.version ? read : props.types;
  const type = list === read ? newest : props.type;
  const router = useRouter();
  const { asking, news, setNews, ask, close, act } = useQuestions();
  const types = useMemo(() => byKey(list), [list]);
  const [document, setDocument] = useState(start.document);
  const [saved, setSaved] = useState(start.document);
  const [number, setNumber] = useState(start.number);
  const [problems, setProblems] = useState([]);
  const [problem, setProblem] = useState(null);
  const [refused, setRefused] = useState("saved");
  const [newer, setNewer] = useState(null);
  const [saving, setSaving] = useState(false);
  const [place, setPlace] = useState([]);
  const [opened, setOpened] = useState(null);
  const [kept, setKept] = useState(start.kept ?? []);
  const [behind, setBehind] = useState(null);
  const [earlier, setEarlier] = useState(Boolean(start.earlier_texts));
  const column = useRef(null);
  const unsaved = !same(document, saved);
  const [leaving, setLeaving] = useLeaving(unsaved && !saving);

  const may = (permission) => project.permissions.includes(permission) && project.state === "active";
  const deleted = Boolean(entry?.deleted_at);
  const disabled = deleted || !may(entry ? "content.update" : "content.create");
  const main = languages.find(({ main }) => main);
  const isMain = language === main.code;
  const shared = type.fields.filter((field) => !field.localized && !field.retired_at);

  function goTo(path) {
    const parts = path.split("/");
    const steps = trail(types, type, document, parts.slice(0, -1));
    // The outermost block opens under its row. Anything deeper takes over the column.
    if (steps.length > 1) setPlace(steps.at(-1).path);
    else {
      setPlace([]);
      if (steps.length) setOpened(steps[0].path.join("/"));
    }
    // After drawing, because the field may be in a part that opens now.
    setTimeout(() => {
      const field =
        window.document.getElementById(path) ?? window.document.getElementById(parts.slice(0, -1).join("/"));
      field?.scrollIntoView({ block: "center" });
      field?.focus();
    }, 50);
  }

  function enter(path) {
    setPlace(path);
    requestAnimationFrame(() => column.current?.focus());
  }

  async function save(base_number = number) {
    if (saving || disabled) return;
    setSaving(true);
    setNews(null);
    const common = { type_version: type.version };
    const { data, error } = entry
      ? await send("POST", `${base}/entries/${entry.id}/document`, {
          language,
          number: base_number,
          document,
          blocks: true,
          ...common,
        })
      : await send("POST", `${base}/entries`, {
          type: type.key,
          document: withEmptied(types, type, document),
          ...common,
        });
    setSaving(false);
    setNewer(null);
    setProblem(null);
    setRefused("saved");
    setBehind(null);
    setProblems(error?.problems ?? []);
    if (!error && !entry) {
      setSaved(document);
      leaveNews("The entry is saved as a draft.");
      return router.replace(`${base}/content/${data.id}`);
    }
    if (!error) {
      // What somebody wrote while it was on its way stays, and is not saved yet.
      setDocument((now) => (now === document ? data.document : now));
      setSaved(data.document);
      setNumber(data.number);
      setEarlier(false);
      setKept(data.kept ?? []);
      setNews(`Saved as version ${data.number}.`);
      return router.refresh();
    }
    if (error.code === "not_signed_in") {
      return setProblem("You are signed out. Sign in again in a new tab, then save here. Your text is still here.");
    }
    if (error.code === "changed_meanwhile") return setNewer(true);
    if (error.code === "type_changed") return takeType();
    if (error.problems?.length) return goTo(error.problems[0].path);
    if (error.code === "already_exists") {
      return setProblem("This type has only one entry, and it is there already. Look among the deleted ones too.");
    }
    setProblem(generalProblem(error, "saves").text);
  }

  /** Somebody published the type. What is written here moves to the fields as they are now. */
  async function takeType() {
    const { data, error } = await get(`${base}/types`);
    const next = data?.types.find(({ id }) => id === type.id);
    if (!next) return setProblem(generalProblem(error ?? {}, "saves").text);
    const after = byKey(data.types);
    const now = follow(types, after, type, document);
    setDocument((written) => follow(types, after, type, written));
    setSaved(follow(types, after, type, saved));
    setRead(data.types);
    setNews({ tone: "warning", text: whatChanged(type, next, ({ key }) => valueOf(now, key) !== undefined) });
    window.scrollTo({ top: 0 });
  }

  async function saveMine() {
    const { data, error } = await get(
      `${base}/entries/${entry.id}/document?language=${encodeURIComponent(language)}&blocks=true`,
    );
    if (error) return setProblem(generalProblem(error).text);
    await save(data.number);
  }

  /** Takes the blocks of the main language, so that somebody can write over them. */
  async function startWithMain(path) {
    const name = languageName(main.code);
    const { data, error } = await get(
      `${base}/entries/${entry.id}/document?language=${encodeURIComponent(main.code)}&blocks=true`,
    );
    const text = data && readAt(data.document, path);
    if (error) return setNews({ tone: "danger", text: generalProblem(error).text });
    if (!text) return setNews({ tone: "warning", text: `There is no ${name} text yet.` });
    change(path, text);
    setNews(`The ${name} blocks are in place. Write over them in ${languageName(language)}. Nothing is saved yet.`);
  }

  /** Returns the text of a problem that belongs to the question. */
  async function publish(environment, at) {
    const wrong = await act("POST", `${base}/entries/${entry.id}/${at ? "plans" : "publish"}`, {
      body: { ...(at && { action: "publish", at }), environment, language, number },
      explain: (error) => {
        if (error.problems?.length) {
          close();
          setRefused("published");
          setBehind(error.problems.some(({ problem }) => problem === "not_released") ? environment : null);
          setProblems(error.problems);
          goTo(error.problems[0].path);
          return " ";
        }
        if (error.code === "types_not_released") {
          return <NotReleased base={base} project={project} type={type} kind={environment} />;
        }
        return SAID.includes(error.code) ? error.message : timeProblem(error);
      },
      done: (data) =>
        at ? "It is planned. You can cancel it until then." : publishedNews(number, PLACES[environment], data),
    });
    return wrong === " " ? undefined : wrong;
  }

  const takeOffline = (environment) => (at) =>
    act("POST", `${base}/entries/${entry.id}/${at ? "plans" : "unpublish"}`, {
      body: { ...(at && { action: "unpublish", at }), environment, language },
      explain: timeProblem,
      done: () =>
        at
          ? "It is planned. You can cancel it until then."
          : `The copy on ${PLACES[environment].toLowerCase()} is offline.`,
    });

  const reviewed = (path, body, done) =>
    act("POST", `${base}/entries/${entry.id}/${path}`, {
      body: { language, number, ...body },
      explain: (error) => SAID.includes(error.code) && error.message,
      done: () => done,
    });

  const change = (path, value) => {
    setDocument((before) => writeAt(before, path, value));
    setNews(null);
    setProblems((before) =>
      before.filter((problem) => {
        const at = path.join("/");
        return problem.path !== at && !problem.path.startsWith(`${at}/`);
      }),
    );
  };

  const unread = kept
    .filter(({ path }) => readAt(document, path.split("/")) === undefined)
    .map((one) => ({ path: one.path, name: problemWords(types, type, document, one)[0] }));
  const steps = trail(types, type, document, place);
  const notAllowed = disabled ? [] : refusedTexts(types, type, document);
  const holder = place.length ? readAt(document, place) : document;
  const here = `${base}/content/${entry?.id}`;
  const live = entry?.live.find(at("production", language));
  const mayPublishHere = (kind) => mayPublishTo(project, kind);
  const places = environments.filter(({ kind }) => mayPublishHere(kind));
  const mayPublish = !deleted && number > 0 && places.length > 0;
  const unpublished = mayPublish && (live?.number !== number || live.left_out);
  const shows = !deleted && type.preview_path && environments.some((place) => place.preview_works);
  const offline = asking?.startsWith?.("offline ") && asking.slice(8);
  const cancelled = asking?.startsWith?.("plan ") && entry.planned.find(({ id }) => id === asking.slice(5));
  const others = entry?.live.filter((live) => live.environment === offline && live.language !== language).length > 0;
  const written = entry?.versions.find((version) => version.language === language);
  const review = entry?.reviews.find((review) => review.language === language);
  const planned = entry?.planned.filter((plan) => plan.language === language) ?? [];
  const settled = !deleted && !unsaved && !saving && number > 0;
  const waits = type.needs_review && review?.state !== "approved";
  const mayAsk = settled && may("content.update") && !["asked", "approved"].includes(review?.state);
  const mayReview =
    settled &&
    may("content.review") &&
    !written?.yours &&
    (review ? review.state !== "approved" : Boolean(type.needs_review));
  // The step that comes next stands at the top. The others stand beside what they belong to.
  const next = waits && mayReview && review?.state === "asked" ? "review" : waits && mayAsk ? "ask review" : null;
  const elsewhere = places.some(({ kind }) => kind !== "production");
  function askAtTop(id, event) {
    ask(id, event);
    window.scrollTo({ top: 0 });
  }

  return (
    <div
      className="page-full"
      onKeyDown={(event) => {
        if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
          event.preventDefault();
          save();
        }
      }}
    >
      <News news={news} />
      {unread.length > 0 && !deleted && (
        <div className="border-b px-edge py-3.5">
          <Note tone="warning">
            {listed(unread.map(({ name }) => name))} {unread.length > 1 ? "have" : "has"} a new kind, and the earlier{" "}
            {unread.length > 1 ? "values" : "value"} of this entry {unread.length > 1 ? "do" : "does"} not fit.{" "}
            {unread.map(({ path, name }) => (
              <button
                key={path}
                type="button"
                onClick={() => goTo(path)}
                className="mr-3 rounded-md underline decoration-control underline-offset-[3px] hover:decoration-foreground"
              >
                Go to {name}
              </button>
            ))}
          </Note>
        </div>
      )}
      {notAllowed.length > 0 && (
        <div className="border-b px-edge py-3.5">
          <Note tone="warning">
            {type.name} does not allow {listed(notAllowed)}. You can save this draft, but not publish it like this.
          </Note>
        </div>
      )}
      {earlier && !disabled && (
        <div className="border-b px-edge py-3.5">
          <Note tone="wait">
            A text here was written with the earlier editor. It is shown as blocks, and nothing changes until you save.
          </Note>
        </div>
      )}
      <div className="z-10 flex min-h-14 flex-wrap items-center justify-between gap-x-6 gap-y-2 border-b bg-background px-edge py-2 md:sticky md:top-0">
        <TextLink href={`${base}/content?type=${type.key}`} className="text-sm">
          All of type {type.name}
        </TextLink>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2 max-md:w-full max-md:[&>a]:grow max-md:[&>button]:grow">
          <span role="status" className="text-sm text-muted">
            {disabled ? "" : unsaved ? "Not saved yet" : entry ? "Everything is saved" : ""}
          </span>
          {entry && shows && (
            <Button asChild size="compact">
              <a href={`${here}/preview?language=${language}`}>Preview</a>
            </Button>
          )}
          {!disabled && (
            <Button
              variant={unsaved || !(unpublished || next) ? "primary" : "secondary"}
              size="compact"
              aria-disabled={saving}
              onClick={() => save()}
            >
              {saving && <DotLoader />}
              {saving ? "Saving..." : "Save draft"}
            </Button>
          )}
          {next && (
            <Button
              variant="primary"
              size="compact"
              aria-expanded={asking === next}
              onClick={(event) => ask(next, event)}
            >
              {next === "review" ? "Review" : "Ask for review"}
            </Button>
          )}
          {mayPublish && settled && (!waits || elsewhere) && (
            <Button
              variant={unpublished && !waits ? "primary" : "secondary"}
              size="compact"
              aria-expanded={asking === "publish"}
              onClick={(event) => ask("publish", event)}
            >
              Publish
            </Button>
          )}
        </div>
      </div>

      {leaving && (
        <div className="border-b px-edge py-4">
          <Question
            title="Leave without saving?"
            text="What you changed since the last save is lost."
            yes="Leave without saving"
            no="Stay"
            working="Leaving..."
            onNo={() => setLeaving(null)}
            onYes={() => {
              setSaved(document);
              setLeaving(null);
              router.push(leaving);
            }}
          />
        </div>
      )}
      {asking === "publish" && !unsaved && (
        <div className="border-b px-edge py-4">
          <PublishQuestion
            number={number}
            language={language}
            several={languages.length > 1}
            environments={places}
            waits={waits}
            onPublish={publish}
            onNo={close}
          />
        </div>
      )}
      {asking === "ask review" && mayAsk && (
        <div className="border-b px-edge py-4">
          <AskReviewQuestion
            number={number}
            language={language}
            several={languages.length > 1}
            onNo={close}
            onAsk={(note) => reviewed("review", { note }, `You asked for a review of version ${number}.`)}
          />
        </div>
      )}
      {asking === "review" && mayReview && (
        <div className="border-b px-edge py-4">
          <ReviewQuestion
            number={number}
            language={language}
            several={languages.length > 1}
            note={review?.state === "asked" && review.note}
            onNo={close}
            onDecide={(decision, answer) =>
              reviewed(
                "review/decision",
                { decision, answer },
                decision === "approved" ? `Version ${number} is approved.` : "The writer sees that you want changes.",
              )
            }
          />
        </div>
      )}
      {cancelled && (
        <div className="border-b px-edge py-4">
          <Question
            title={cancelled.failed ? "Remove this plan from the list?" : "Cancel this plan?"}
            text={`${planWords(cancelled)}, ${PLACES[cancelled.environment].toLowerCase()}. The entry stays as it is.`}
            yes={cancelled.failed ? "Remove plan" : "Cancel plan"}
            no="Keep it"
            working="Working..."
            onNo={close}
            onYes={() => act("DELETE", `${base}/plans/${cancelled.id}`, { done: () => "The plan is gone." })}
          />
        </div>
      )}
      {offline && (
        <div className="border-b px-edge py-4">
          <OfflineQuestion
            place={offline}
            text={
              offline !== "production" && live
                ? `${PLACES[offline]} then shows what production shows. The draft and all versions stay.`
                : `Websites stop showing it${isMain && others ? ", in every language" : ""}. The draft and all versions stay.`
            }
            onNo={close}
            onOffline={takeOffline(offline)}
          />
        </div>
      )}
      {newer && (
        <div className="border-b px-edge py-4">
          <Question
            title="Someone saved a newer version while you were writing"
            text={
              <>
                Your text is still here. You can{" "}
                <TextLink href={`${here}/versions?language=${language}`} target="_blank">
                  see what they changed
                </TextLink>{" "}
                first. If you save yours, theirs stays among the earlier versions.
              </>
            }
            yes="Save mine as the newest"
            no="Not now"
            working="Saving..."
            tone="primary"
            onNo={() => setNewer(null)}
            onYes={saveMine}
          />
        </div>
      )}
      {(problem || problems.length > 0) && (
        <div className="border-b px-edge py-4">
          <Note role="alert" tone="danger">
            {problem ?? `Nothing was ${refused}. These values need fixing:`}
          </Note>
          {problems.length > 0 && (
            <ul className="mt-2 flex flex-col gap-1.5 pl-[26px]">
              {problems.map((problem) => {
                const [name, words] = problemWords(types, type, document, problem);
                return (
                  <li key={problem.path}>
                    <button
                      type="button"
                      onClick={() => goTo(problem.path)}
                      className="rounded-md text-left underline decoration-control underline-offset-[3px] hover:decoration-foreground"
                    >
                      {name}
                    </button>
                    <span className="text-muted">: {words}</span>
                  </li>
                );
              })}
            </ul>
          )}
          {behind && (
            <p className="mt-2 pl-[26px]">
              {PLACES[behind]} still has an earlier version of {type.name}. It takes what is written here after the next
              release.{" "}
              {mayRelease(project, behind).types && (
                <TextLink href={`${base}/releases/new?from=development&to=${behind}`}>
                  Release {type.name} to {PLACES[behind].toLowerCase()}
                </TextLink>
              )}
            </p>
          )}
        </div>
      )}
      {deleted && (
        <div className="flex flex-wrap items-center justify-between gap-4 border-b px-edge py-4">
          <Note tone="archived">
            This entry is deleted. It is erased for good on <Day at={entry.erase_at} />.
          </Note>
          {may("content.delete") && (
            <Button
              onClick={async () => {
                const wrong = await act("POST", `${base}/entries/${entry.id}/restore`, {
                  done: () => "The entry is back.",
                });
                if (wrong) setNews({ tone: "danger", text: wrong });
              }}
            >
              Restore entry
            </Button>
          )}
        </div>
      )}

      <div className="grid lg:grid-cols-[minmax(0,1fr)_300px]">
        <div ref={column} tabIndex={-1} className="min-w-0 px-edge pt-6 pb-10 outline-none">
          <div className="flex max-w-[616px] flex-col gap-7">
            <div className="flex flex-col gap-1.5">
              {place.length > 0 && (
                <nav aria-label="Inside of" className="flex flex-wrap items-center gap-x-2 text-sm text-muted">
                  {[
                    { path: [], name: entry ? entryTitle(entry) : `New ${type.name.toLowerCase()}` },
                    ...steps.slice(0, -1),
                  ].map(({ path, name }) => (
                    <span key={path.join("/")} className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => {
                          // The outermost block is shown under its row, so its own step leads to the whole entry.
                          if (path.length && trail(types, type, document, path).length === 1) {
                            setOpened(path.join("/"));
                            return enter([]);
                          }
                          enter(path);
                        }}
                        className="min-h-6 rounded-md underline decoration-control underline-offset-[3px] hover:decoration-foreground"
                      >
                        {name}
                      </button>
                      <span aria-hidden="true">/</span>
                    </span>
                  ))}
                </nav>
              )}
              <h1 className="text-2xl leading-[1.2] font-semibold tracking-[-0.01em] wrap-anywhere">
                {steps.at(-1)?.name ?? (entry ? entryTitle(entry) : `New ${type.name.toLowerCase()}`)}
              </h1>
              {!place.length && !isMain && (
                <p className="text-muted">
                  In {languageName(language)}.
                  {shared.length > 0 && (
                    <>
                      {" "}
                      The same in every language: {listed(shared.map(({ name }) => name))}.{" "}
                      <TextLink href={`${here}?language=${main.code}`}>
                        Change {shared.length > 1 ? "them" : "it"} in {languageName(main.code)}
                      </TextLink>
                    </>
                  )}
                </p>
              )}
            </div>
            <Editing.Provider
              value={{
                base,
                types,
                problems,
                kept,
                disabled,
                mayUpload: may("media.upload"),
                change,
                enter,
                opened,
                setOpened,
                startWith: entry && !isMain && { name: languageName(main.code), take: startWithMain },
              }}
            >
              {type.fields.length ? (
                <Fields
                  key={place.join("/")}
                  type={steps.at(-1)?.type ?? type}
                  path={place}
                  value={holder}
                  nested={place.length > 0}
                  only={(field) => place.length > 0 || isMain || field.localized}
                />
              ) : (
                <p className="text-muted">
                  This type has no fields yet.{" "}
                  {may("types.manage") && <TextLink href={typePath(base, type)}>Add the first one</TextLink>}
                </p>
              )}
            </Editing.Provider>
          </div>
        </div>

        <aside
          aria-label="About this entry"
          className="flex flex-col gap-7 border-t px-edge pt-6 pb-10 lg:border-t-0 lg:border-l lg:px-6"
        >
          <Facts
            narrow
            rows={[
              [
                "Type",
                <span key="type">
                  <TextLink href={typePath(base, type)}>
                    {type.name}, version {type.version}
                  </TextLink>
                </span>,
              ],
              ["Newest", number || "None yet"],
              ...(written
                ? [
                    [
                      "Saved",
                      <span key="saved">
                        <When at={written.changed_at} />
                        {written.changed_by && ` by ${written.changed_by}`}
                      </span>,
                    ],
                  ]
                : []),
            ]}
          />
          {entry && number > 0 && (
            <p>
              <TextLink href={`${here}/versions?language=${language}`}>Compare earlier versions</TextLink>
            </p>
          )}
          {number > 0 && !deleted && (review || type.needs_review || mayAsk) && (
            <ReviewPanel review={review} needed={type.needs_review} number={number}>
              {mayReview && next !== "review" && (
                <Button size="compact" className="mt-1" onClick={(event) => askAtTop("review", event)}>
                  Review
                </Button>
              )}
              {mayAsk && next !== "ask review" && (
                <Button size="compact" className="mt-1" onClick={(event) => askAtTop("ask review", event)}>
                  Ask for review
                </Button>
              )}
            </ReviewPanel>
          )}
          {entry && !deleted && environments.length > 0 && (
            <LiveList
              entry={entry}
              language={language}
              number={number}
              environments={environments}
              mayPublish={mayPublishHere}
              onOffline={(kind, event) => askAtTop(`offline ${kind}`, event)}
            />
          )}
          {planned.length > 0 && (
            <PlannedList
              plans={planned}
              mayPublish={mayPublishHere}
              onCancel={(plan, event) => askAtTop(`plan ${plan.id}`, event)}
            />
          )}
          {entry && languages.length > 1 && (
            <nav aria-label="Languages" className="flex flex-col gap-1.5">
              <h2 className="font-medium">Languages</h2>
              <ul className="divide-y border-y">
                {languages.map(({ code }) => (
                  <li key={code} className="flex flex-wrap items-baseline justify-between gap-x-3 py-2">
                    {code === language ? (
                      <span aria-current="page" className="font-medium">
                        {languageName(code)}
                      </span>
                    ) : (
                      <TextLink href={`${here}?language=${code}`}>{languageName(code)}</TextLink>
                    )}
                    <span className="text-sm text-muted">
                      {entry.languages.includes(code) ? "Written" : "Not written yet"}
                    </span>
                  </li>
                ))}
              </ul>
            </nav>
          )}
          {!entry && languages.length > 1 && (
            <p className="text-sm text-muted">
              Start in {languageName(main.code)}. After the first save you can write the other languages.
            </p>
          )}
          {uses?.entries.length > 0 && (
            <div className="flex flex-col gap-1.5">
              <h2 className="font-medium">Used by</h2>
              <ul className="divide-y border-y">
                {uses.entries.slice(0, 8).map((other) => (
                  <li key={other.id} className="py-2">
                    <TextLink href={`${base}/content/${other.id}`}>{entryTitle(other)}</TextLink>
                    <span className="block text-sm text-muted">{types[other.type]?.name}</span>
                  </li>
                ))}
              </ul>
              {(uses.entries.length > 8 || uses.more) && (
                <p className="text-sm text-muted">And others. These are the ones that changed last.</p>
              )}
            </div>
          )}
        </aside>
      </div>

      {entry && !deleted && !place.length && may("content.delete") && (
        <SettingsGroup title="Delete" description="In every language. It can be restored for 30 days.">
          {asking === "delete" ? (
            <Question
              title={`Delete ${entryTitle(entry)}?`}
              text="It moves to the deleted entries, and is erased for good after 30 days. Its address is free for another entry at once."
              yes="Delete entry"
              working="Deleting..."
              onNo={close}
              onYes={() =>
                act("DELETE", `${base}/entries/${entry.id}`, {
                  explain: (error) =>
                    (error.code === "still_live" && error.message) ||
                    (error.code === "in_use" &&
                      "Other entries point to it. Take it out of them first. They are listed under Used by."),
                  done: () => {
                    setSaved(document);
                    leaveNews(`${entryTitle(entry)} is deleted. You can restore it for 30 days.`);
                    router.push(`${base}/content?type=${type.key}`);
                  },
                })
              }
            />
          ) : (
            <SettingsItem
              name="Delete this entry"
              text={
                entry.live.length
                  ? "Websites still show it. Take it offline first."
                  : uses?.entries.length
                    ? "Other entries point to it. Take it out of them first."
                    : "No other entry points to it."
              }
            >
              {!uses?.entries.length && !entry.live.length && (
                <Button variant="danger" onClick={(event) => ask("delete", event)}>
                  Delete entry
                </Button>
              )}
            </SettingsItem>
          )}
        </SettingsGroup>
      )}
    </div>
  );
}
