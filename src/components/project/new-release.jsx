"use client";

import { useState, useTransition } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { entryTitle } from "@/components/content/reference";
import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { ActionButton } from "@/components/ui/action-button";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { LinkButton } from "@/components/ui/link-button";
import { RowAction, RowLink, RowName } from "@/components/ui/row-actions";
import { Select } from "@/components/ui/select";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { send } from "@/lib/api-client";
import { count } from "@/lib/count";
import { PLACES } from "@/lib/environments";
import { languageName } from "@/lib/languages";
import { mayRelease } from "@/lib/permissions";
import { generalProblem } from "@/lib/problems";
import { inFull, inShort, moves, namesOf, place, problemWords } from "@/lib/releases";
import { together } from "@/lib/together";

const DIFFERENCES = { new: ["success", "New"], changed: ["wait", "Changed"] };
const MOST = 1000;

const Difference = ({ state }) => <Status tone={DIFFERENCES[state][0]}>{DIFFERENCES[state][1]}</Status>;

/** One list to choose from. `rows` are `{ id, name, under, state, narrow, last }`. */
function Chooser({ label, title, text, to, last, rows, chosen, onChange, empty }) {
  const every = rows.length > 0 && rows.every(({ id }) => chosen.has(id));
  const toggle = (id) => {
    const next = new Set(chosen);
    if (!next.delete(id)) next.add(id);
    onChange(next);
  };
  return (
    <Section>
      <div className="flex flex-wrap items-start justify-between gap-4 px-edge pt-5 pb-4 md:pt-6">
        <div className="max-w-[640px]">
          <h2 className="text-lg leading-[1.4] font-medium">{title}</h2>
          <p className="text-muted">{text}</p>
        </div>
        {rows.length > 1 && (
          <Button
            size="compact"
            aria-label={`Choose ${every ? "none" : "all"} of the ${label}`}
            onClick={() => onChange(new Set(every ? [] : rows.map(({ id }) => id)))}
          >
            Choose {every ? "none" : "all"}
          </Button>
        )}
      </div>
      {rows.length ? (
        <DataTable
          label={title}
          columns={[
            { name: "Name", width: "w-[46%] @max-3xl:w-auto" },
            { name: `Compared with ${place(to)}`, wide: true, width: "w-[24%]" },
            { name: last, wide: true, width: "w-[30%]" },
          ]}
          rows={rows.map(({ id, name, under, state, last }) => ({
            id,
            cells: [
              <CheckRow
                key="name"
                checked={chosen.has(id)}
                onChange={() => toggle(id)}
                label={<span className="wrap-anywhere">{name}</span>}
                why={
                  <>
                    {under}
                    <NarrowOnly>
                      {DIFFERENCES[state][1]}. {last}
                    </NarrowOnly>
                  </>
                }
              />,
              <Difference key="state" state={state} />,
              last,
            ],
          }))}
        />
      ) : (
        <p className="px-edge pb-6 text-muted">{empty}</p>
      )}
    </Section>
  );
}

const inLanguages = (languages) => together(languages.map(({ language }) => languageName(language)));

function versionWords({ number, before, approved_by }) {
  const words =
    before === null
      ? `version ${number}`
      : before === number
        ? `version ${number} again, with the fields that were left out before`
        : `version ${number} replaces version ${before}`;
  return approved_by ? `${words}, approved by ${approved_by}` : words;
}

function entryWords({ state, languages }) {
  const all = languages.map((one) =>
    languages.length > 1 ? `${languageName(one.language)}: ${versionWords(one)}` : versionWords(one),
  );
  return `${DIFFERENCES[state][1]}. ${all.map((words) => words[0].toUpperCase() + words.slice(1)).join(". ")}.`;
}

/** Exactly what a release will do, before it starts. */
function Summary({ summary, from, to }) {
  return (
    <>
      {summary.types.length > 0 && (
        <SettingsGroup title="Content types" description={`Counts for every entry in ${place(to)}.`}>
          {summary.types.map((of) => (
            <SettingsItem key={of.id} name={of.name} text={inFull(of, from)} />
          ))}
        </SettingsGroup>
      )}
      {summary.entries.length > 0 && (
        <SettingsGroup title="Entries" description="Exactly these versions, also if someone writes on.">
          {summary.entries.map((entry) => (
            <SettingsItem key={entry.id} name={entryTitle(entry)} text={entryWords(entry)} />
          ))}
        </SettingsGroup>
      )}
      <SettingsGroup title="Stays as it is" description="Never part of a release.">
        <SettingsItem name="API keys, websites, webhooks and apps" text={`${PLACES[to]} keeps its own.`} />
        {summary.only_there > 0 && (
          <SettingsItem
            name={`${count(summary.only_there, "entry", "entries")} that ${summary.only_there === 1 ? "exists" : "exist"} only in ${place(to)}`}
            text="A release never deletes anything."
          />
        )}
      </SettingsGroup>
    </>
  );
}

const PROBLEM_COLUMNS = [
  { name: "Entry or type", width: "w-[30%] @max-3xl:w-auto" },
  { name: "What is wrong", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

/** Every reason at once. `onAdd(kind, id)` and `onLeave(kind, id)` change the choice and check it again. */
function Problems({ base, problems, pair, names, idOf, onAdd, onLeave }) {
  function action(problem, title) {
    const { problem: word, entry, type, other, other_title, other_type, can_add, language } = problem;
    if (can_add) {
      const missing = other_type ?? (word === "types_not_released" ? type : null);
      const add = missing ? ["types", idOf(missing)] : ["entries", other];
      const name = missing ? names.type(missing) : (other_title ?? "it");
      if (add[1]) return <RowAction onClick={() => onAdd(...add)}>Add {name}</RowAction>;
    }
    if (["not_published", "gone", "entry_deleted"].includes(word)) {
      return (
        <RowAction aria-label={`Leave out ${title}`} onClick={() => onLeave("entries", entry)}>
          Leave out
        </RowAction>
      );
    }
    if (!entry) return null;
    return (
      <RowLink
        href={`${base}/content/${entry}${language ? `?language=${language}` : ""}`}
        label={`Open entry ${title}`}
      >
        Open entry
      </RowLink>
    );
  }
  return (
    <Section>
      <DataTable
        label="Problems"
        columns={PROBLEM_COLUMNS}
        rows={problems.map((problem, index) => {
          const title = problem.entry ? entryTitle(problem) : problem.type ? names.type(problem.type) : "This choice";
          const [short, full] = problemWords(problem, pair, names);
          return {
            id: index,
            cells: [
              <RowName key="name" name={title} under={problem.language && languageName(problem.language)}>
                <NarrowOnly>{short}</NarrowOnly>
              </RowName>,
              full,
              action(problem, title),
            ],
          };
        })}
      />
    </Section>
  );
}

/** What is chosen at the start: the same as in `again`, or all types when the target has none yet. */
function firstChoice({ types, same_types, entries }, again) {
  const among = (list, ids) => new Set(list.map(({ id }) => id).filter((id) => ids.includes(id)));
  if (again) {
    return {
      types: among(
        types,
        again.moved_types.map(({ id }) => id),
      ),
      entries: among(
        entries,
        again.moved_entries.map(({ id }) => id),
      ),
    };
  }
  const nothingYet = same_types === 0 && types.every(({ state }) => state === "new");
  return { types: new Set(nothingYet ? types.map(({ id }) => id) : []), entries: new Set() };
}

/** `sources` and `targets` are kinds of environments. `differences` compares `from` with `to`. */
export function NewRelease({ project, base, sources, targets, from, to, differences, types, again }) {
  const router = useRouter();
  const [reading, startReading] = useTransition();
  const [pair, setPair] = useState({ from, to });
  const [chosen, setChosen] = useState(() => firstChoice(differences, again));
  const [checked, setChecked] = useState(null);
  const [news, setNews] = useState(null);
  // Another pair has other things to choose from.
  const [compared, setCompared] = useState(`${from} ${to}`);
  if (compared !== `${from} ${to}`) {
    setCompared(`${from} ${to}`);
    setPair({ from, to });
    setChosen(firstChoice(differences));
  }

  const may = mayRelease(project, to);
  const target = project.environments.find(({ kind }) => kind === to);
  const path = `${base}/environments/${target.id}/promotions`;
  const names = namesOf(types, [...(checked?.entries ?? []), ...differences.entries]);
  const number = { types: chosen.types.size, entries: chosen.entries.size };
  const nothing = !number.types && !number.entries;

  function choosePair(change) {
    const next = { ...pair, ...change };
    // The other one makes room when both would be the same.
    if (next.from === next.to) {
      if (change.to) next.from = sources.find((kind) => kind !== next.to);
      else next.to = targets.find((kind) => kind !== next.from) ?? pair.to;
    }
    if (next.from === next.to) return;
    setPair(next);
    startReading(() => router.replace(`${base}/releases/new?from=${next.from}&to=${next.to}`, { scroll: false }));
  }

  function show(next, text) {
    setChecked(next);
    setNews(text);
    window.scrollTo({ top: 0 });
    document.getElementById("content")?.focus({ preventScroll: true });
  }

  /** Returns the text of a problem that stands at the button. */
  async function check(choice = chosen, changed = false) {
    const sent = { from, types: [...choice.types], entries: [...choice.entries] };
    const { data, error } = await send("POST", `${path}/check`, sent);
    if (error?.code === "not_signed_in") return void router.refresh();
    if (error?.fields?.entries === "too_many") return `One release moves at most ${MOST} entries. Choose fewer.`;
    if (error) return generalProblem(error, "checks").text;
    // One ID for one summary, so sending it twice starts one release.
    const next = { ...data, id: crypto.randomUUID(), sent };
    if (data.problems.length) {
      const many = data.problems.length;
      show(next, {
        tone: "danger",
        text: `${many === 1 ? "One thing has" : `${many} things have`} to be solved first. Nothing was changed.`,
      });
    } else if (changed) {
      show(next, {
        tone: "warning",
        text: "Something changed after you saw the summary, so it was checked again. Look at it once more.",
      });
    } else show(next, `Checked just now. Everything that moves fits ${place(to)}.`);
  }

  async function start() {
    const { data, error } = await send("POST", path, { id: checked.id, seen: checked.seen, ...checked.sent });
    if (error?.code === "not_signed_in") return void router.refresh();
    if (error?.code === "changed_meanwhile") return check(chosen, true);
    if (error) return generalProblem(error, "releases").text;
    router.push(`${base}/releases/${data.id}`);
  }

  async function change(kind, id, add) {
    const next = { ...chosen, [kind]: new Set(chosen[kind]) };
    if (add) next[kind].add(id);
    else next[kind].delete(id);
    setChosen(next);
    if (!next.types.size && !next.entries.size) return show(null, null);
    const problem = await check(next);
    if (problem) setNews({ tone: "danger", text: problem });
  }

  if (checked) {
    const wrong = checked.problems.length > 0;
    return (
      <>
        <News news={news} />
        <p className="relative -mb-3 px-edge pt-5 text-sm">
          <LinkButton
            onClick={() => {
              show(null, null);
              router.refresh();
            }}
          >
            Choose again
          </LinkButton>
        </p>
        <PageHeader
          title={`Release to ${place(to)}`}
          description={
            wrong
              ? "Solve these, or leave the entries out."
              : "This is exactly what will happen. All of it, or nothing."
          }
        >
          {wrong && (
            <ActionButton key={checked.id} variant="primary" working="Checking..." run={() => check()}>
              Check again
            </ActionButton>
          )}
        </PageHeader>
        {wrong ? (
          <Problems
            base={base}
            problems={checked.problems}
            pair={{ from, to }}
            names={names}
            idOf={(key) => types.find((type) => type.key === key)?.id}
            onAdd={(kind, id) => change(kind, id, true)}
            onLeave={(kind, id) => change(kind, id, false)}
          />
        ) : (
          <>
            <Summary summary={checked} from={from} to={to} />
            <Section>
              <div className="flex flex-wrap items-end gap-3 px-edge py-5 md:py-6">
                <ActionButton key={checked.id} variant="primary" working="Starting..." run={start}>
                  Release to {place(to)}
                </ActionButton>
                <Button asChild>
                  <Link href={`${base}/releases`}>Cancel</Link>
                </Button>
              </div>
            </Section>
          </>
        )}
      </>
    );
  }

  const [here, there] = [place(from), place(to)];
  const same = differences.same_entries;
  const only = differences.only_there;
  const sentences = [
    `Published in ${here}.`,
    same > 0 && `${count(same, "other is", "others are")} the same in both.`,
    only > 0 &&
      `${count(only, "entry exists", "entries exist")} only in ${there} and ${only === 1 ? "stays" : "stay"} there.`,
    differences.more && `This list shows the ${MOST} that were published last.`,
  ];
  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/releases`}>All releases</BackLink>
      <PageHeader
        title="New release"
        description="Choose what moves. Nothing changes until you have seen the summary."
      />
      <SettingsGroup title="From and to" description="Both keep their own copy.">
        <div className="grid max-w-[480px] gap-5 sm:grid-cols-2">
          <Select
            label="From"
            name="from"
            value={pair.from}
            onChange={({ target }) => choosePair({ from: target.value })}
            options={sources.map((kind) => [kind, PLACES[kind]])}
          />
          <Select
            label="To"
            name="to"
            value={pair.to}
            onChange={({ target }) => choosePair({ to: target.value })}
            options={targets.map((kind) => [kind, PLACES[kind]])}
          />
        </div>
      </SettingsGroup>
      <div aria-busy={reading}>
        {to === "development" ? null : may.types ? (
          <Chooser
            label="content types"
            title="Content types"
            text={
              differences.same_types
                ? `${count(differences.same_types, "other type is", "other types are")} the same in both.`
                : `${PLACES[to]} uses its own copy until you release a newer one.`
            }
            to={to}
            last="What is different"
            chosen={chosen.types}
            onChange={(types) => setChosen({ ...chosen, types })}
            empty={`${PLACES[to]} has the same types as ${here}.`}
            rows={differences.types.map((of) => {
              const users = differences.entries.filter(
                ({ id, needs }) => chosen.entries.has(id) && needs.includes(of.key),
              );
              return {
                id: of.id,
                name: of.name,
                state: of.state,
                last: inShort(of),
                under: users.length
                  ? count(users.length, "chosen entry uses it", "chosen entries use it")
                  : "No chosen entry uses it",
              };
            })}
          />
        ) : (
          differences.types.length > 0 && (
            <SettingsGroup title="Content types" description={`${PLACES[to]} uses its own copy.`}>
              <SettingsItem
                name={`${count(differences.types.length, "type is", "types are")} different`}
                text={`Your role does not include releasing types to ${there}. Someone else has to do it first when an entry needs one.`}
              />
            </SettingsGroup>
          )
        )}
        {may.entries ? (
          <Chooser
            label="entries"
            title="Entries"
            text={sentences.filter(Boolean).join(" ")}
            to={to}
            last="Last published"
            chosen={chosen.entries}
            onChange={(entries) => setChosen({ ...chosen, entries })}
            empty={
              same || only
                ? `${PLACES[to]} has every entry of ${here} in the same version.`
                : `Nothing is published in ${here}. Publish an entry there first.`
            }
            rows={differences.entries.map((entry) => ({
              id: entry.id,
              name: entryTitle(entry),
              under: names.type(entry.type),
              state: entry.state,
              last: (
                <>
                  <When at={entry.published_at} />, {inLanguages(entry.languages)}
                </>
              ),
            }))}
          />
        ) : (
          <SettingsGroup title="Entries" description={sentences[0]}>
            <SettingsItem
              name={`${count(differences.entries.length, "entry is", "entries are")} different`}
              text={`Your role does not include publishing to ${there}.`}
            />
          </SettingsGroup>
        )}
      </div>
      <Section>
        <div className="flex flex-wrap items-center justify-between gap-4 px-edge py-5 md:py-6">
          <p role="status">{nothing ? "Nothing chosen yet" : `${moves(number)} chosen`}</p>
          <div className="flex flex-wrap items-end gap-3">
            <Button asChild>
              <Link href={`${base}/releases`}>Cancel</Link>
            </Button>
            <ActionButton
              variant="primary"
              working="Checking..."
              run={() => (nothing ? "Choose at least one content type or entry." : check())}
            >
              Check release
            </ActionButton>
          </div>
        </div>
      </Section>
    </>
  );
}
