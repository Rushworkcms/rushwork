"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CheckCircleIcon, CircleDashedIcon, PencilSimpleIcon } from "@phosphor-icons/react";

import { Canvas } from "@/components/content/builder/canvas";
import { Inspector, INSPECTOR_TABS } from "@/components/content/builder/inspector";
import { KindIcon } from "@/components/content/builder/kinds";
import { Library } from "@/components/content/builder/library";
import { Preview } from "@/components/content/builder/preview";
import { Band, TypeHeader } from "@/components/content/builder/type-header";
import { Cross } from "@/components/layout/cross";
import { News } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { DotLoader } from "@/components/ui/dot-loader";
import { Note } from "@/components/ui/note";
import { Question } from "@/components/ui/question";
import { When } from "@/components/ui/when";
import { get, send } from "@/lib/api-client";
import { cn } from "@/lib/cn";
import { useLeaving } from "@/lib/leaving";
import { useNews } from "@/lib/news";
import { mayPublishTypes, mayRelease } from "@/lib/permissions";
import { generalProblem } from "@/lib/problems";
import { byKey } from "@/lib/shapes";
import { listed } from "@/lib/type-changes";
import { draftField, draftWords, freeKey, sameField, toSend, typePath, withKey } from "@/lib/types";

const MOST_FIELDS = 60;
const fieldsOf = (list) => list.map(draftField);
const isSame = (one, other) =>
  one.length === other.length && one.every((field, place) => sameField(toSend(field), toSend(other[place])));

/** The width of the builder itself, because the sidebar can be wide or narrow. */
function useWidth() {
  const box = useRef(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const watch = new ResizeObserver(([{ contentRect }]) => setWidth(contentRect.width));
    watch.observe(box.current);
    return () => watch.disconnect();
  }, []);
  return [box, width];
}

/** What differs between two drafts, field by field. */
function differences(mine, theirs) {
  const other = (list, field) => list.find(({ id, uid }) => (field.id ? id === field.id : uid === field.uid));
  const rows = mine.flatMap((field) => {
    const found = other(theirs, field);
    if (!found) return [[field, "Only on this page"]];
    return sameField(toSend(field), toSend(found)) ? [] : [[field, "Different on this page and in the saved draft"]];
  });
  const gone = theirs.filter((field) => !other(mine, field)).map((field) => [field, "Only in the saved draft"]);
  return [...rows, ...gone];
}

const State = ({ icon: Icon, children }) => (
  <span className="flex items-start gap-2">
    <Icon size={16} aria-hidden="true" className="mt-[3px] shrink-0 text-muted" />
    <span>{children}</span>
  </span>
);

const FIRST_FIELD = {
  collection: "Most types start with a name and an address. The first text field names the entry in lists.",
  single: "Add the first field, such as a title. The first text field names the entry in lists.",
  component: "Add the first field. A quote, for example, has a text and a person.",
};

function Empty({ kind, onStart, onAdd }) {
  return (
    <div className="flex flex-col items-start gap-4 border-t px-(--row) py-6">
      <h3 className="text-lg font-medium">No fields yet</h3>
      <p className="max-w-[560px] text-muted">{FIRST_FIELD[kind]}</p>
      <div className="flex flex-wrap gap-3">
        {kind === "collection" && <Button onClick={onStart}>Add name and address</Button>}
        <Button onClick={onAdd}>Add a field</Button>
      </div>
    </div>
  );
}

/**
 * The fields of a type. Everything happens on this page until somebody saves, and one save sends the whole draft.
 * `open` is `{ field, tab }` from the address, for the way back from the review.
 */
export function Builder({ project, base, type, types, kinds, draft, layout, open = {} }) {
  const router = useRouter();
  const [news, setNews] = useNews();
  const [box, width] = useWidth();
  const at = typePath(base, type);
  const api = `${base}/types/${type.id}`;

  const manages = project.permissions.includes("types.manage");
  const mayChange = manages && project.state === "active" && !type.archived_at;
  const mayPublish = mayPublishTypes(project);
  const component = type.kind === "component";

  const published = useMemo(() => fieldsOf(type.fields), [type]);
  const [about, setAbout] = useState(draft);
  const [saved, setSaved] = useState(() => (draft ? fieldsOf(draft.fields) : published));
  const [fields, setFields] = useState(saved);
  const [chosen, setChosen] = useState(() => saved.find(({ id }) => id === open.field)?.uid ?? null);
  const [tab, setTab] = useState(INSPECTOR_TABS.includes(open.tab) ? open.tab : INSPECTOR_TABS[0]);
  const [view, setView] = useState("list");
  const [adding, setAdding] = useState(false);
  const [working, setWorking] = useState(null);
  const [failed, setFailed] = useState(null);
  const [conflict, setConflict] = useState(null);
  const [comparing, setComparing] = useState(false);
  const [said, setSaid] = useState("");
  const [added, setAdded] = useState(0);

  const unsaved = !isSame(fields, saved);
  const [leaving, setLeaving] = useLeaving(unsaved && !working);
  const changes = about?.changes.length ?? 0;
  const hasDraft = Boolean(about) && (changes > 0 || about.moved);

  const wasRetired = (field) => published.find(({ id }) => id === field.id)?.retired;
  const shown = fields.filter((field) => !(field.retired && wasRetired(field)));
  const retired = fields.filter((field) => field.retired && wasRetired(field));
  const active = fields.filter((field) => !field.retired);
  const current = fields.find(({ uid }) => uid === chosen);
  const words = {
    kinds: useMemo(() => byKeyOfKind(kinds), [kinds]),
    types: useMemo(() => byKey(types), [types]),
    fields,
  };

  const wide = layout === "wide";
  const beside = wide && width >= 760;

  function focusOn(selector, all = false) {
    requestAnimationFrame(() => {
      const found = box.current?.querySelector(selector);
      found?.focus();
      if (all) found?.select();
    });
  }

  function change(uid, parts, key) {
    setFields((before) => {
      const next = before.map((field) => (field.uid === uid ? { ...field, ...parts } : field));
      return key === undefined ? next : withKey(next, uid, key);
    });
  }

  function add(made, words) {
    const place = chosen && current && !current.retired ? fields.indexOf(current) + 1 : lastShown() + 1;
    setFields([...fields.slice(0, place), ...made, ...fields.slice(place)]);
    setChosen(made.at(-1).uid);
    setTab(INSPECTOR_TABS[0]);
    setView("list");
    setAdded(added + 1);
    setAdding(false);
    setSaid(words);
    // Typing replaces the name of the kind.
    focusOn("#f-name", true);
  }
  const lastShown = () => fields.indexOf(shown.at(-1));

  function fresh(kind, name, more = {}) {
    const key = more.key ?? freeKey(name, fields);
    const section = !current?.retired && current?.settings.section;
    const settings = section && kind.settings.includes("section") ? { section } : {};
    const field = { key, name, help: "", shape: kind.start, required: false, localized: false, settings };
    return draftField({ uid: `new-${crypto.randomUUID()}`, ...field, ...more });
  }

  const addKind = (kind) => add([fresh(kind, kind.name)], `${kind.name} is added. Give it a name.`);
  const start = () =>
    add(
      [
        fresh(words.kinds.text, "Name", { required: true, localized: true }),
        fresh(words.kinds.slug, "Address", { required: true }),
      ],
      "Name and Address are added.",
    );

  function duplicate() {
    const name = `${current.name} copy`.slice(0, 80);
    const { id: _, uid: __, ...rest } = current;
    add(
      [draftField({ uid: `new-${crypto.randomUUID()}`, ...rest, name, key: freeKey(name, fields) })],
      `${name} is added.`,
    );
  }

  /** A new field goes, because nobody ever had it. A published one stays with its values, and can come back. */
  function retire(field) {
    if (published.some(({ id }) => id === field.id)) {
      change(field.uid, { retired: true });
      setSaid(`${field.name} is retired in this draft.`);
      return focusOn(`[data-field="${field.uid}"] button`);
    }
    const place = shown.indexOf(field);
    const next = shown[place + 1] ?? shown[place - 1];
    setFields(fields.filter(({ uid }) => uid !== field.uid));
    setChosen(null);
    setSaid(`${field.name} is removed.`);
    focusOn(next ? `[data-field="${next.uid}"] button` : "button");
  }

  function restore(uid) {
    const field = fields.find((field) => field.uid === uid);
    // Another field may have taken its name in the meantime.
    const others = active.filter((other) => other.uid !== uid);
    const key = others.some((other) => other.key === field.key) ? freeKey(field.name, others) : field.key;
    change(uid, { retired: false, key });
    setChosen(uid);
    setSaid(`${field.name} is back.`);
    focusOn(`[data-field="${uid}"] button`);
  }

  function move(from, to) {
    const next = [...shown];
    next.splice(to, 0, ...next.splice(from, 1));
    setFields([...next, ...retired]);
  }

  function closeLibrary() {
    setAdding(false);
    focusOn("[data-add]");
  }

  const refused = (kind) => {
    if (fields.length >= MOST_FIELDS) return `a type has at most ${MOST_FIELDS} fields`;
    if (kind !== "slug") return "";
    if (component) return "not in a component";
    return active.some(({ shape }) => shape.kind === "slug") ? "one is enough" : "";
  };

  /** Returns whether the draft is saved now. `revision` is another one than on this page to save over somebody. */
  async function save(revision = about?.revision ?? 0) {
    if (working) return false;
    setWorking("save");
    setNews(null);
    setFailed(null);
    const sent = fields;
    const body = { revision, based_on: type.version, fields: sent.map(toSend) };
    const { data, error } = await send("PUT", `${api}/draft`, body);
    setWorking(null);
    if (error) {
      if (error.code === "changed_meanwhile") await meet();
      else setFailed(whySaveFailed(error));
      window.scrollTo({ top: 0 });
      return false;
    }
    // The answer has the fields in the same order, and the new ones have their IDs.
    const kept = sent.filter((field) => !field.retired || field.id);
    const now = data.fields.map((field, place) => ({ ...draftField(field), uid: kept[place]?.uid ?? field.id }));
    setSaved(now);
    setFields((typed) =>
      typed.map((field) => {
        const answer = now.find(({ uid }) => uid === field.uid);
        if (!answer) return field;
        return sent.includes(field) ? answer : { ...field, id: answer.id };
      }),
    );
    setAbout(data);
    setConflict(null);
    setComparing(false);
    router.refresh();
    return true;
  }

  /** Somebody else was faster. Shows who, and what they have. */
  async function meet() {
    const { data } = await get(`${api}/draft`);
    // Without a draft, somebody published or discarded it.
    setConflict(data ?? { gone: true });
  }

  function load() {
    if (conflict.gone) return void window.location.reload();
    const theirs = fieldsOf(conflict.fields);
    setAbout(conflict);
    setSaved(theirs);
    setFields(theirs);
    setChosen(null);
    setConflict(null);
    setComparing(false);
    setNews("This is the saved draft now.");
  }

  async function saveDraft() {
    if (await save()) setNews(`The draft is saved. ${uses()}`);
  }
  const uses = () =>
    type.version ? `Development still uses version ${type.version}.` : "Websites get nothing of it before you publish.";

  async function review() {
    if (unsaved && !(await save())) return;
    setWorking("review");
    router.push(`${at}/review`);
  }

  async function reopen() {
    setWorking("reopen");
    const { error } = await send("POST", `${api}/reopen`);
    setWorking(null);
    setNews(error ? { tone: "danger", text: generalProblem(error).text } : `${type.name} is open again.`);
    if (!error) router.refresh();
  }

  const status = unsaved ? (
    <State icon={PencilSimpleIcon}>Changes that are not saved</State>
  ) : hasDraft ? (
    <State icon={CircleDashedIcon}>
      {changes ? draftWords(changes) : "Draft with another order"}, saved <When at={about.changed_at} inside />
      {about.changed_by && ` by ${about.changed_by}`}
    </State>
  ) : (
    <State icon={type.version ? CheckCircleIcon : CircleDashedIcon}>
      {type.version ? `No changes since version ${type.version}` : "Nothing is published yet."}
    </State>
  );

  const inUse = type.version ? `Development uses version ${type.version}.` : "Nothing is published yet.";
  const readOnlyWords =
    type.archived_at || manages
      ? inUse
      : `${type.version ? `This is version ${type.version}, which development uses.` : "Nothing is published yet."} Your role cannot change it.`;
  const changedNames = differences(fields, saved).map(([{ name }]) => name || "A field without a name");
  const namesOfChanged = changedNames.length ? listed(changedNames) : "The order of the fields";

  const inspector = current && (
    <Inspector
      key={current.uid}
      {...{ field: current, fields, base, type, words, mayChange, tab }}
      before={published.find(({ id }) => id === current.id)}
      onTab={setTab}
      onChange={(parts, key) => change(current.uid, parts, key)}
      onKey={(key) => change(current.uid, {}, key)}
      onDuplicate={duplicate}
      onRetire={() => retire(current)}
      onRestore={() => restore(current.uid)}
    />
  );
  const offered = { kinds, refused, onAdd: addKind };
  // Opens with a click, and stands beside the list where there is room for it.
  const column = mayChange && wide;

  return (
    <div className="flex flex-1 flex-col">
      <News news={project.state === "archived" ? ARCHIVED : news} />
      {leaving && (
        <div className="border-b px-edge py-4">
          <Question
            title="Leave without saving?"
            text={`${namesOfChanged} ${changedNames.length > 1 ? "have" : "has"} changes that are not in the draft yet.`}
            yes="Leave without saving"
            no="Stay here"
            working="Leaving..."
            onNo={() => setLeaving(null)}
            onYes={() => {
              setFields(saved);
              setLeaving(null);
              router.push(leaving);
            }}
          />
        </div>
      )}
      {conflict && (
        <div role="alert" className="flex flex-col gap-4 border-b px-edge py-4">
          <Note tone="warning">
            {conflict.gone ? (
              "Somebody published or discarded this draft while you were working on it."
            ) : (
              <>
                {conflict.changed_by ?? "Somebody"} saved this draft <When at={conflict.changed_at} inside />, while you
                were working on it.
              </>
            )}{" "}
            Your changes are still on this page, and they are not saved.
          </Note>
          <div className="flex flex-wrap gap-3">
            {!conflict.gone && (
              <Button size="compact" aria-expanded={comparing} onClick={() => setComparing(!comparing)}>
                See what is different
              </Button>
            )}
            <Button size="compact" onClick={load}>
              {conflict.gone ? "Load the type again" : "Load the saved draft"}
            </Button>
          </div>
          {comparing && (
            <div className="flex max-w-[640px] flex-col items-start gap-4">
              <ul className="w-full divide-y border-y">
                {differences(fields, fieldsOf(conflict.fields)).map(([field, where]) => (
                  <li key={field.uid} className="flex flex-wrap justify-between gap-x-4 py-2">
                    <span className="flex items-center gap-2 font-medium">
                      <KindIcon kind={field.shape.kind} />
                      {field.name}
                    </span>
                    <span className="text-sm text-muted">{where}</span>
                  </li>
                ))}
              </ul>
              <Button size="compact" onClick={() => save(conflict.revision)}>
                Save mine over it
              </Button>
            </div>
          )}
        </div>
      )}
      {failed && (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 border-b px-edge py-3.5"
        >
          <Note tone="danger">{failed}</Note>
          <Button size="compact" onClick={saveDraft}>
            Save again
          </Button>
        </div>
      )}
      <TypeHeader
        base={base}
        type={type}
        current=""
        description={
          mayChange
            ? type.version
              ? `Development uses version ${type.version}.`
              : "Nothing reaches a website before you publish."
            : readOnlyWords
        }
        status={mayChange && status}
      >
        {mayChange && (unsaved || hasDraft) && (
          <>
            <Button
              variant={mayPublish ? "secondary" : "primary"}
              aria-disabled={!unsaved || Boolean(working)}
              onClick={() => unsaved && saveDraft()}
            >
              {working === "save" && <DotLoader />}
              {working === "save" ? "Saving..." : "Save draft"}
            </Button>
            {mayPublish && (
              <Button variant="primary" aria-disabled={Boolean(working)} onClick={review}>
                {working === "review" && <DotLoader />}
                {working === "review" ? "Checking..." : "Review changes"}
              </Button>
            )}
          </>
        )}
        {mayChange && !unsaved && !hasDraft && type.version > 0 && mayRelease(project, "staging").types && (
          <Button asChild>
            <Link href={`${base}/releases/new?from=development&to=staging`}>Prepare a release</Link>
          </Button>
        )}
      </TypeHeader>
      {mayChange && !mayPublish && (
        <Band tone="wait">
          You can prepare this draft. Somebody whose role may publish content types has to publish it.
        </Band>
      )}
      {type.archived_at && project.state === "active" && (
        <Band
          tone="archived"
          actions={
            manages && (
              <Button size="compact" aria-disabled={Boolean(working)} onClick={reopen}>
                {working === "reopen" ? "Reopening..." : "Reopen type"}
              </Button>
            )
          }
        >
          This type is archived. Nobody can create new entries. Websites still get those it has.
        </Band>
      )}
      <div ref={box} className="@container/builder relative flex flex-1 flex-col border-t [--row:var(--edge)]">
        <Cross className="-top-1.5 -left-1.5 no-sidebar:hidden" />
        {adding && mayChange && (
          <div className={cn(column && "tall:@min-[1120px]/builder:hidden")}>
            <Library {...offered} onClose={closeLibrary} />
          </div>
        )}
        <div
          className={cn(
            "grid flex-1 grid-cols-[minmax(0,1fr)]",
            beside && current && "grid-cols-[minmax(0,1fr)_360px]",
            column && "tall:@min-[1120px]/builder:[--row:24px]",
            column &&
              (beside && current
                ? "tall:@min-[1120px]/builder:grid-cols-[240px_minmax(0,1fr)_360px]"
                : "tall:@min-[1120px]/builder:grid-cols-[240px_minmax(0,1fr)]"),
          )}
        >
          {column && (
            <div className="hidden border-r pl-2 tall:@min-[1120px]/builder:block">
              <Library {...offered} beside />
            </div>
          )}
          <section aria-label="Fields" className="min-w-0 pt-5 pb-7">
            <div className="flex flex-wrap items-center justify-between gap-3 px-(--row) pb-4">
              <h2 className="text-lg leading-[1.4] font-medium">
                {active.length} {active.length === 1 ? "field" : "fields"}
              </h2>
              <div className="flex flex-wrap items-center gap-3 max-md:w-full max-md:justify-between">
                <Choice
                  key={added}
                  label="Show the fields as"
                  hideLabel
                  size="compact"
                  name="view"
                  defaultValue={view}
                  options={[
                    ["list", "List"],
                    ["preview", "Preview"],
                  ]}
                  onChange={setView}
                />
                {mayChange && (
                  <Button
                    data-add
                    size="compact"
                    aria-expanded={adding}
                    className={cn(column && "tall:@min-[1120px]/builder:hidden")}
                    onClick={() => setAdding(!adding)}
                  >
                    Add a field
                  </Button>
                )}
              </div>
            </div>
            {view === "preview" ? (
              <Preview
                key={JSON.stringify(active.map(({ uid, key, shape }) => [uid, key, shape]))}
                base={base}
                type={{ ...type, fields: active }}
                types={words.types}
              />
            ) : fields.length ? (
              <Canvas
                {...{ shown, retired, published, words, chosen, mayChange }}
                below={!beside && inspector}
                onChoose={setChosen}
                onMove={move}
                onRestore={restore}
              />
            ) : mayChange ? (
              <Empty kind={type.kind} onStart={start} onAdd={() => setAdding(true)} />
            ) : (
              <p className="border-t px-(--row) py-6 text-muted">This type has no fields yet.</p>
            )}
          </section>
          {beside && inspector && (
            <aside aria-label="Chosen field" className="border-l">
              <div className="sticky top-0 px-6 pt-5 pb-7">{inspector}</div>
            </aside>
          )}
        </div>
        <p role="status" className="sr-only">
          {said}
        </p>
      </div>
    </div>
  );
}

const ARCHIVED = { tone: "archived", text: "This project is archived. Nothing in it can be changed." };
const byKeyOfKind = (kinds) => Object.fromEntries(kinds.map((kind) => [kind.kind, kind]));

const SAVE_FAILED = {
  too_many: `A type can have at most ${MOST_FIELDS} fields, retired ones included. Remove a new one.`,
  too_large: "This draft is too large to save. Shorten the texts and patterns, or move fields into a component.",
  type_archived: "Somebody archived this type. Reopen it in its settings, then save again.",
};
function whySaveFailed(error) {
  if (Object.hasOwn(SAVE_FAILED, error.code ?? "")) return SAVE_FAILED[error.code];
  if (error.code === "invalid_fields")
    return "One of the numbers or limits cannot be read. Check the rules of the fields.";
  return `The draft was not saved. ${generalProblem(error, "saves").text} Your changes are still on this page.`;
}
