"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { DotLoader } from "@/components/ui/dot-loader";
import { RowLink, RowName } from "@/components/ui/row-actions";
import { TextLink } from "@/components/ui/text-link";
import { send } from "@/lib/api-client";
import { count, toSolve } from "@/lib/count";
import { languageName } from "@/lib/languages";
import { leaveNews } from "@/lib/news";
import { mayPublishTypes } from "@/lib/permissions";
import { generalProblem } from "@/lib/problems";
import { byKey, formWords, isUnfit, problemText, unfitText } from "@/lib/shapes";
import { changeWords, draftProblem, listed, losses, tabOf } from "@/lib/type-changes";
import { draftField, startWords, typePath } from "@/lib/types";

const COLUMNS = {
  problems: [
    { name: "Field", width: "w-[30%] @max-3xl:w-auto" },
    { name: "What is wrong", wide: true },
    { name: "Actions", quiet: true, width: "w-px" },
  ],
  misfits: [
    { name: "Entry", width: "w-[34%] @max-3xl:w-auto" },
    { name: "Field", wide: true },
    { name: "Why", wide: true },
    { name: "Actions", quiet: true, width: "w-px" },
  ],
};
const Code = ({ children }) => <span className="font-mono text-sm">{children}</span>;

/** What the draft does to the entries of one type, field by field. */
function effectWords({ entries, fields }, names, component) {
  const said = fields.flatMap(({ id, within, holding, filled, unfit, missing, hidden }) => {
    const name = names[id] ?? "A field";
    const place =
      component && within
        ? `${count(holding, "entry", "entries")} ${holding === 1 ? "has" : "have"} one in ${within}. `
        : "";
    const parts = [
      unfit > 0 && `${count(unfit, "entry has", "entries have")} a value in ${name} that no longer fits, of ${filled}.`,
      missing > 0 && `${count(missing, "entry needs", "entries need")} a value in ${name} before publishing again.`,
      hidden > 0 &&
        `${count(hidden, "entry has", "entries have")} a text of ${name} in another language that nobody would see any more.`,
    ].filter(Boolean);
    return parts.length || place ? [place + (parts.join(" ") || `Every value of ${name} fits.`)] : [];
  });
  if (!entries) return "It has no entries yet.";
  return said.length
    ? [...new Set(said)].join(" ")
    : `${count(entries, "entry keeps all its", "entries keep all their")} values.`;
}

/** Staging and production, together when they have the same version. */
function laterWords(environments) {
  const later = environments.filter(({ environment }) => environment !== "development");
  if (!later.length) return "They do not have this type yet. They get it with a release.";
  const versions = [...new Set(later.map(({ version }) => version))];
  const say = (version) => (version ? `version ${version}` : "the version they have");
  if (versions.length === 1 && later.length > 1) return `They keep ${say(versions[0])} until the next release.`;
  const each = later.map(({ environment, version }) => `${environment} keeps ${say(version)}`);
  const words = `${each.join(", and ")} until the next release.`;
  return words[0].toUpperCase() + words.slice(1);
}

export function Review({ project, base, type, types, kinds, draft }) {
  const router = useRouter();
  const [state, setState] = useState({ step: "checking" });
  const [round, setRound] = useState(0);
  const [agreed, setAgreed] = useState({});
  const [filled, setFilled] = useState([]);
  const [publishing, setPublishing] = useState(false);
  const [problem, setProblem] = useState(null);
  const at = typePath(base, type);
  const api = `${base}/types/${type.id}`;
  const component = type.kind === "component";

  useEffect(() => {
    let current = true;
    // The page before may still be asking for the draft of somebody who was faster, so each round reads again.
    send("POST", `${api}/draft/check`).then(({ data, error }) => {
      if (current) setState(error ? { step: "failed", error } : { step: "checked", review: data });
    });
    return () => {
      current = false;
    };
  }, [api, round]);

  function again() {
    setState({ step: "checking" });
    setProblem(null);
    setAgreed({});
    setFilled([]);
    setRound(round + 1);
    router.refresh();
  }

  const { step, review, error } = state;
  const fields = draft.fields.map(draftField);
  const before = type.fields.map(draftField);
  const words = { kinds: Object.fromEntries(kinds.map((kind) => [kind.kind, kind])), types: byKey(types), fields };
  const names = Object.fromEntries(fields.map(({ id, name }) => [id, name]));
  const find = (list, id) => list.find((field) => field.id === id);
  // Somebody saved after this page was opened, so the sentences below would be about another draft.
  const stale = step === "checked" && review.revision !== draft.revision;

  const problems = review?.problems ?? [];
  const effects = review?.effects;
  const changes = review?.changes ?? [];
  const unfit = effects?.misfits ?? [];
  const missing = effects?.types.flatMap((one) => one.fields).reduce((sum, field) => sum + field.missing, 0) ?? 0;
  const noUnfit = effects?.types.flatMap((one) => one.fields).reduce((sum, field) => sum + field.unfit, 0) ?? 0;
  const nothing = step === "checked" && !review.changes.length && !review.moved;
  const turned = changes.filter((note) => note.changes.includes("kind_changed"));
  const isTurned = ({ id }) => turned.some((note) => note.id === id);
  const newForms = changes.filter((note) => note.settings.includes("form") && !isTurned(note));
  const less = losses(changes, fields, before, words.kinds);
  // Without another kind the value stays where it is, and only a rule is broken.
  const emptied = (effects?.types ?? []).flatMap((one) => one.fields).filter((field) => field.unfit > 0);
  const emptyNames = [...new Set(emptied.filter(isTurned).map(({ id }) => names[id]))];
  const allEmpty = emptyNames.length > 0 && emptied.every(isTurned);
  const fillable = component
    ? []
    : (effects?.types ?? []).flatMap((one) => one.fields).filter(({ empty }) => empty > 0);
  // A website that was never entered in the Studio is known by its key alone.
  const onWebsites = [
    review?.websites && count(review.websites, "website"),
    review?.keys && count(review.keys, "API key"),
  ].filter(Boolean);
  const readers = [...onWebsites, review?.apps && count(review.apps, "app")].filter(Boolean);
  const ticks = [
    noUnfit > 0 && {
      id: "unfit",
      label: allEmpty
        ? `Publish with ${count(noUnfit, "empty value", "empty values")} of ${listed(emptyNames)}`
        : `Publish although ${count(noUnfit, "value does", "values do")} not fit`,
      why: allEmpty
        ? "Somebody has to fill them in before these entries can be published again."
        : "Somebody has to correct them before these entries can be published again.",
    },
    less.length > 0 && {
      id: "less",
      label: `Show less of ${listed(less.map(({ name }) => name))} from now on`,
      why: `${[...new Set(less.map(({ explanation }) => explanation))].join(" ")} Rushwork keeps the old values.`,
    },
    newForms.length > 0 &&
      onWebsites.length > 0 && {
        id: "form",
        label: "Every website that reads development can show the new form",
        why: "The page Field types in the documentation shows how it looks.",
      },
  ].filter(Boolean);
  const ready = ticks.every(({ id }) => agreed[id]);

  async function publish() {
    if (publishing || !ready) return;
    setPublishing(true);
    setProblem(null);
    const { data, error } = await send("POST", `${api}/publish`, {
      revision: review.revision,
      seen: review.seen,
      fill: filled,
    });
    if (!error) {
      leaveNews(`Version ${data.number} is published. Development uses it from now on.`);
      router.push(data.jobs.length ? `${at}/versions` : at);
      router.refresh();
      return;
    }
    setPublishing(false);
    window.scrollTo({ top: 0 });
    if (error.code === "changed_meanwhile") {
      return setProblem(
        "Somebody changed the draft after you opened this page. Nothing was published. Look at the changes again.",
      );
    }
    if (error.code === "no_changes")
      return setProblem("The draft is the same as the newest version, so there is nothing to publish.");
    if (error.code === "invalid_content") return again();
    setProblem(`Nothing was published. ${generalProblem(error, "tries").text}`);
  }

  const news =
    problem || stale
      ? {
          tone: "warning",
          text: problem ?? "Somebody changed the draft after you opened this page. Look at the changes again.",
        }
      : step === "failed"
        ? { tone: "danger", text: failedWords(error) }
        : step === "checking"
          ? null
          : problems.length
            ? { tone: "danger", text: toSolve(problems.length) }
            : noUnfit
              ? {
                  tone: "warning",
                  text: allEmpty
                    ? `${count(noUnfit, "value does", "values do")} not fit. You can publish, but ${listed(emptyNames)} will be empty in these entries.`
                    : `${count(noUnfit, "value does", "values do")} not fit. You can publish, and Rushwork keeps the old values.`,
                }
              : missing
                ? {
                    tone: "warning",
                    text: `${count(missing, "entry needs", "entries need")} a value before they can be published again.`,
                  }
                : newForms.length && onWebsites.length
                  ? {
                      tone: "warning",
                      text: `${listed(onWebsites)} can read ${listed(newForms.map(({ name }) => name))} in development. Every website has to know the new form before you publish this.`,
                    }
                  : {
                      tone: "success",
                      text: nothing
                        ? "The draft is the same as the newest version."
                        : "Checked just now. Every value fits.",
                    };
  const mustAgain = step === "failed" || stale || problem;

  return (
    <>
      <News news={news} />
      <BackLink href={at}>Back to the fields</BackLink>
      <PageHeader
        title={`Review changes to ${type.name}`}
        description={
          problems.length
            ? "Solve these, then check again."
            : component
              ? "A component changes in every type that uses it."
              : "Read this before you publish to development. Entries and their versions are not rewritten."
        }
      >
        {(mustAgain || problems.length > 0) && (
          <Button variant="primary" onClick={again}>
            {problems.length || step === "failed" ? "Check again" : "Look again"}
          </Button>
        )}
      </PageHeader>
      {step === "checking" && (
        <Section>
          <p role="status" className="flex items-center gap-2.5 px-edge py-6 text-muted">
            <DotLoader />
            Reading the entries in development, to see what would change. This can take a few seconds.
          </p>
        </Section>
      )}
      {problems.length > 0 && (
        <Section>
          <DataTable
            label="What has to be solved"
            columns={COLUMNS.problems}
            rows={problems.map((one, index) => {
              const text = draftProblem(one, formWords("field").shape, problemText);
              return {
                id: index,
                cells: [
                  <RowName key="name" name={one.name || "A field without a name"} under={one.key} mono>
                    <NarrowOnly>{text}</NarrowOnly>
                  </RowName>,
                  text,
                  <RowLink
                    key="open"
                    href={`${at}?field=${one.field}&tab=${tabOf(one.setting)}`}
                    label={`Open field ${one.name}`}
                  >
                    Open field
                  </RowLink>,
                ],
              };
            })}
          />
        </Section>
      )}
      {step === "checked" && !problems.length && !stale && (
        <>
          {unfit.length > 0 && (
            <Section>
              <div className="flex flex-col gap-1 px-edge pt-6 pb-4">
                <h2 className="text-lg font-medium">Values that do not fit</h2>
                <p className="max-w-[640px] text-muted">
                  {allEmpty
                    ? "Rushwork keeps the old values. They come back if you change the kind again."
                    : "Rushwork keeps them. Correct them before you publish these entries again."}
                  {noUnfit > unfit.length && ` These are the first ${unfit.length}.`}
                </p>
              </div>
              <DataTable
                label="Values that do not fit"
                columns={COLUMNS.misfits}
                rows={unfit.map(({ entry, title, type: key, language, path, ...one }) => {
                  const name = title ?? "Without a title";
                  // Deeper inside there is only the way to it.
                  const field = key === type.key && fields.find((field) => field.key === path);
                  const why = isUnfit(one) ? `It ${unfitText(one)}.` : problemText(one);
                  return {
                    id: `${entry} ${language} ${path}`,
                    cells: [
                      <RowName
                        key="entry"
                        name={name}
                        under={`${words.types[key]?.name ?? key}, ${languageName(language)}`}
                      >
                        <NarrowOnly>
                          {field ? field.name : path}: {why}
                        </NarrowOnly>
                      </RowName>,
                      field ? field.name : <Code key="path">{path}</Code>,
                      why,
                      <RowLink
                        key="open"
                        href={`${base}/content/${entry}?language=${language}`}
                        label={`Open entry ${name}`}
                      >
                        Open entry
                      </RowLink>,
                    ],
                  };
                })}
              />
            </Section>
          )}
          <SettingsGroup
            title="What changes"
            description={type.version ? `Compared with version ${type.version}.` : "This is the first version."}
          >
            {review.changes.map((note) => {
              const now = find(fields, note.id);
              const { text, renamed } = changeWords(note, now, find(before, note.id), words);
              return (
                <SettingsItem
                  key={note.id}
                  name={note.name}
                  text={
                    <>
                      {renamed && (
                        <>
                          New API name. Websites get <Code>{renamed[0]}</Code> instead of <Code>{renamed[1]}</Code>. The
                          values stay.{" "}
                        </>
                      )}
                      {text}
                    </>
                  }
                />
              );
            })}
            {review.moved && (
              <SettingsItem name="Order" text="Editors see the fields in another order. Websites notice nothing." />
            )}
            {nothing && <p className="text-muted">Nothing. Change a field first.</p>}
          </SettingsGroup>
          {!nothing && (
            <>
              {component && (
                <SettingsGroup title="Where it is used" description="All of them change together.">
                  {effects.types.length ? (
                    effects.types.map((one) => (
                      <SettingsItem key={one.key} name={one.name} text={effectWords(one, names, true)} />
                    ))
                  ) : (
                    <p className="text-muted">No type with entries uses it yet.</p>
                  )}
                </SettingsGroup>
              )}
              <SettingsGroup title="What this does" description="Counted just now, in development.">
                {!component && (
                  <SettingsItem
                    name="Entries"
                    text={
                      <>
                        {effects.types.length
                          ? effects.types.map((one) => effectWords(one, names, false)).join(" ")
                          : "It has no entries yet."}
                        {effects.more && " There are more entries than were read, so the real numbers are higher."}
                      </>
                    }
                  />
                )}
                {effects.approvals > 0 && (
                  <SettingsItem
                    name="Approvals"
                    text={`${count(effects.approvals, "approved entry needs", "approved entries need")} a new approval, because ${listed(turned.map(({ name }) => name))} changed ${turned.length > 1 ? "their" : "its"} kind.`}
                  />
                )}
                <SettingsItem
                  name="Websites and apps"
                  text={
                    readers.length ? (
                      <>
                        Everything that reads development gets the new form at once. {listed(readers)} can read{" "}
                        <Code>{type.key}</Code> there.
                      </>
                    ) : (
                      "No website, no API key and no app reads development."
                    )
                  }
                />
                <SettingsItem
                  name="Staging and production"
                  text={
                    <>
                      {laterWords(review.environments)}
                      {review.made_private.length > 0 && review.environments.length > 1 && (
                        <>
                          {" "}
                          Until then they keep showing <Code>{review.made_private.join(", ")}</Code>, which is private
                          in this draft.{" "}
                          <TextLink href={`${base}/releases/new?from=development&to=production`}>
                            Prepare a release
                          </TextLink>
                        </>
                      )}
                    </>
                  }
                />
              </SettingsGroup>
              {fillable.length > 0 && mayPublishTypes(project) && (
                <SettingsGroup title="Entries that exist" description="Optional.">
                  <div>
                    {fillable.map(({ id, empty }) => {
                      const { name, shape, settings } = find(fields, id);
                      return (
                        <CheckRow
                          key={id}
                          label={`Set ${name} to ${startWords(settings.default, shape)} in ${count(empty, "entry", "entries")}`}
                          why={`Without this, ${name} is empty there. Each entry gets a new version. Published versions stay as they are.`}
                          checked={filled.includes(id)}
                          onChange={({ target }) =>
                            setFilled(target.checked ? [...filled, id] : filled.filter((other) => other !== id))
                          }
                        />
                      );
                    })}
                  </div>
                </SettingsGroup>
              )}
              <Section>
                <div className="flex flex-col gap-5 px-edge py-5 md:py-6">
                  {mayPublishTypes(project) ? (
                    <>
                      {ticks.length > 0 && (
                        <div className="max-w-[640px]">
                          {ticks.map(({ id, label, why }) => (
                            <CheckRow
                              key={id}
                              label={label}
                              why={why}
                              checked={agreed[id] ?? false}
                              onChange={({ target }) => setAgreed({ ...agreed, [id]: target.checked })}
                            />
                          ))}
                        </div>
                      )}
                      <div className="flex flex-wrap gap-3">
                        <Button
                          variant="primary"
                          aria-disabled={publishing || !ready}
                          className="aria-disabled:opacity-60"
                          onClick={publish}
                        >
                          {publishing && <DotLoader />}
                          {publishing ? "Publishing..." : `Publish version ${review.number}`}
                        </Button>
                        <Button asChild>
                          <Link href={at}>Back to the fields</Link>
                        </Button>
                      </div>
                    </>
                  ) : (
                    <p className="text-muted">Somebody whose role may publish content types has to publish it.</p>
                  )}
                </div>
              </Section>
            </>
          )}
        </>
      )}
    </>
  );
}

const failedWords = (error) =>
  error.code === "not_found"
    ? "This draft is no longer there. Somebody published or discarded it."
    : `The check did not finish. Nothing was changed. ${generalProblem(error, "checks").text}`;
