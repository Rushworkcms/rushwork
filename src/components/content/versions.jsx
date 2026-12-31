"use client";

import { useEffect, useState } from "react";
import Link from "next/link";

import { entryTitle } from "@/components/content/reference";
import { BackLink, News, PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Note } from "@/components/ui/note";
import { Question } from "@/components/ui/question";
import { When } from "@/components/ui/when";
import { get } from "@/lib/api-client";
import { cn } from "@/lib/cn";
import { compare } from "@/lib/document";
import { languageName } from "@/lib/languages";
import { leaveNews } from "@/lib/news";
import { useQuestions } from "@/lib/questions";
import { compareWords } from "@/lib/rich-text";
import { byKey, problemText } from "@/lib/shapes";

function Side({ word, text, className }) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <span className="text-sm text-muted">{word}</span>
      <span className={cn("min-h-9 rounded-md bg-subtle px-3 py-2 wrap-anywhere whitespace-pre-line", className)}>
        {text || <span className="text-muted">Empty</span>}
      </span>
    </div>
  );
}

const LOOK = {
  new: "underline decoration-2 underline-offset-[3px]",
  removed: "text-muted line-through",
};
/** The words of one side. New ones are underlined and removed ones crossed out, and screen readers hear both. */
const Words = ({ parts }) =>
  parts.map(({ text, is }, index) => {
    if (!is || !text.trim()) return <span key={index}>{text}</span>;
    const Mark = is === "new" ? "ins" : "del";
    return (
      <Mark key={index} className={LOOK[is]}>
        {text}
      </Mark>
    );
  });

function TextSides({ words: [before, after], change }) {
  const [old, now] = compareWords(change.before, change.after);
  return (
    <>
      <Side word={before} text={change.before && <Words parts={old} />} />
      <Side word={after} text={change.after && <Words parts={now} />} />
    </>
  );
}

/** What entries or files are called, for a field that holds their IDs. */
function useNames(base, changes) {
  const [names, setNames] = useState({});
  const wanted = JSON.stringify(
    ["entries", "media"].map((list) => [
      list,
      [
        ...new Set(
          changes.filter((change) => change.list === list).flatMap(({ before, after }) => [...before, ...after]),
        ),
      ],
    ]),
  );
  useEffect(() => {
    let current = true;
    for (const [list, ids] of JSON.parse(wanted)) {
      if (!ids.length) continue;
      get(`${base}/${list}?ids=${ids.slice(0, 200).join(",")}`).then(({ data }) => {
        if (!current || !data) return;
        const read = data[list].map((one) => [one.id, list === "media" ? one.name : entryTitle(one)]);
        const gone = ids.map((id) => [id, list === "media" ? "A deleted file" : "A deleted entry"]);
        setNames((before) => ({ ...before, ...Object.fromEntries([...gone, ...read]) }));
      });
    }
    return () => {
      current = false;
    };
  }, [base, wanted]);
  return (value) => (Array.isArray(value) ? value.map((id) => names[id] ?? "Loading...").join("\n") : value);
}

/** `chosen` is one version, `newest` the one that counts now. Both hold their document. */
export function Versions({ project, base, entry, type, types, language, versions, more, chosen, newest }) {
  const { news, ask, asking, close, act, router } = useQuestions();
  const [problems, setProblems] = useState([]);
  const here = `${base}/content/${entry.id}`;
  const to = (number) => `${here}/versions?language=${language}&number=${number}`;
  const isNewest = chosen.number === newest.number;
  const changes = compare(byKey(types), type, chosen.document, newest.document);
  const inWords = useNames(base, changes);
  const sides = [`Version ${chosen.number}`, `Version ${newest.number}, the newest`];
  const mayRestore =
    !isNewest && !entry.deleted_at && project.state === "active" && project.permissions.includes("content.update");

  return (
    <div className="page-full">
      <News news={news} />
      <BackLink href={`${here}?language=${language}`}>Back to {entryTitle(entry)}</BackLink>
      <PageHeader
        title="Earlier versions"
        description={`Every save is kept. ${languageName(language)}, ${newest.number} ${newest.number === 1 ? "version" : "versions"}.`}
      />
      <Section>
        <div className="grid lg:grid-cols-[280px_minmax(0,1fr)]">
          <nav aria-label="Versions" className="border-b lg:border-r lg:border-b-0">
            <ol className="divide-y">
              {versions.map(({ number, saved_at, saved_by }) => (
                <li key={number}>
                  <Link
                    href={to(number)}
                    scroll={false}
                    aria-current={number === chosen.number ? "page" : undefined}
                    className="block px-edge py-2.5 hover:bg-subtle focus-visible:-outline-offset-2 aria-[current=page]:bg-subtle"
                  >
                    <span className="font-medium">
                      Version {number}
                      {number === newest.number && <span className="font-normal text-muted">, the newest</span>}
                    </span>
                    <span className="block text-sm text-muted">
                      <When at={saved_at} />
                      {saved_by && `, ${saved_by}`}
                    </span>
                  </Link>
                </li>
              ))}
            </ol>
            {more && (
              <p className="px-edge py-3">
                <Button asChild size="compact">
                  <Link href={`${to(chosen.number)}&before=${versions.at(-1).number}`}>Older versions</Link>
                </Button>
              </p>
            )}
          </nav>
          <div className="flex min-w-0 flex-col gap-6 px-edge py-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <h2 className="text-lg font-medium">
                {isNewest ? `Version ${chosen.number} is the newest` : `Version ${chosen.number} and the newest one`}
              </h2>
              {mayRestore && changes.length > 0 && asking !== "restore" && (
                <Button onClick={(event) => ask("restore", event)}>Use version {chosen.number} again</Button>
              )}
            </div>
            {asking === "restore" && (
              <Question
                title={`Use version ${chosen.number} again?`}
                text={`It is saved once more as version ${newest.number + 1}. Nothing in between is lost.`}
                yes="Use it again"
                working="Saving..."
                tone="primary"
                onNo={close}
                onYes={() =>
                  act("POST", `${base}/entries/${entry.id}/document`, {
                    body: { language, number: newest.number, document: chosen.document, blocks: true },
                    explain: (error) => {
                      setProblems(error.problems ?? []);
                      if (error.problems) return "This version no longer fits the fields of its type.";
                      return (
                        error.code === "changed_meanwhile" &&
                        "Someone saved a newer version just now. Reload the page and look again."
                      );
                    },
                    done: () => {
                      leaveNews(`Version ${chosen.number} counts again.`);
                      router.push(`${here}?language=${language}`);
                    },
                  })
                }
              >
                {problems.length > 0 && (
                  <ul className="flex flex-col gap-1">
                    {problems.map((problem) => (
                      <li key={problem.path}>
                        {problem.path}:{" "}
                        {problemText(problem, type.fields.find(({ key }) => key === problem.path)?.shape.kind)}
                      </li>
                    ))}
                  </ul>
                )}
              </Question>
            )}
            {isNewest ? (
              <p className="text-muted">Choose an earlier version to see what is different.</p>
            ) : changes.length ? (
              <dl className="flex flex-col divide-y border-y">
                {changes.map((change) => (
                  <div key={change.path} className="py-4">
                    <dt className="mb-2 flex flex-wrap items-baseline justify-between gap-x-4">
                      <span className="font-medium">{change.name}</span>
                      <span className="text-sm text-muted">
                        {[change.change, change.note].filter(Boolean).join(". ")}
                      </span>
                    </dt>
                    <dd className="grid gap-3 md:grid-cols-2">
                      {change.text && <TextSides words={sides} change={change} />}
                      {!change.text && change.before !== undefined && (
                        <>
                          <Side word={sides[0]} text={inWords(change.before)} />
                          <Side word={sides[1]} text={inWords(change.after)} />
                        </>
                      )}
                    </dd>
                  </div>
                ))}
              </dl>
            ) : (
              <Note tone="success">Both versions are the same.</Note>
            )}
          </div>
        </div>
      </Section>
    </div>
  );
}
