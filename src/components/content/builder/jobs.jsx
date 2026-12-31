"use client";

import { useEffect, useState } from "react";

import { SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Status } from "@/components/ui/status";
import { DotLoader } from "@/components/ui/dot-loader";
import { When } from "@/components/ui/when";
import { get } from "@/lib/api-client";
import { count } from "@/lib/count";
import { mayPublishTypes } from "@/lib/permissions";
import { startWords } from "@/lib/types";

const isOpen = ({ state }) => state === "waiting" || state === "running";
const STATES = {
  waiting: ["wait", "Waiting"],
  finished: ["success", "Done"],
  failed: ["danger", "Failed"],
  stopped: ["muted", "Stopped"],
};
/** Why it ended before it was done, in the words of the server. */
const REASONS = {
  newer_version: "It stopped, because the content type has a newer version since.",
  permission_denied: "It stopped, because whoever started it may no longer do this.",
  project_archived: "It stopped when the project was archived.",
  project_suspended: "It stopped when the project was suspended.",
  project_deleted: "It stopped when the project was deleted.",
};
const EXPLAIN = {
  job_over: "It is over already.",
  job_not_over: "It is running already.",
  job_done: "It is done already.",
  newer_version: "The content type has a newer version since, so this work cannot go on.",
};

function nameOf({ kind, field_id, environment }, fields) {
  if (kind === "clean") return `Take private values out of the copies in ${environment}`;
  const field = fields.find(({ id }) => id === field_id);
  const start = field?.settings?.default;
  if (!field) return "Fill a field";
  return start === undefined ? `Fill ${field.name}` : `Set ${field.name} to ${startWords(start, field.shape)}`;
}

function wordsOf(job, name) {
  const { kind, state, total, done, skipped, problem } = job;
  const left = Math.max(0, total - done - skipped);
  const others = skipped
    ? ` ${count(skipped, "entry was", "entries were")} left as ${skipped === 1 ? "it was" : "they were"}, because another value there does not fit its field.`
    : "";
  if (state === "waiting") return "It starts in a moment. You can leave this page.";
  if (state === "running") return `${done} of ${count(total, "entry", "entries")}. You can leave this page.${others}`;
  if (state === "finished") {
    if (kind === "clean") return "The copies no longer hold them.";
    return total
      ? `${done} of ${count(total, "entry is", "entries are")} done.${others}`
      : "There was nothing to fill.";
  }
  const why = REASONS[problem] ?? (state === "failed" ? "The server could not finish it." : "");
  if (kind === "clean") return `${why} Websites still do not get these values.`;
  const kept = total ? `${done} of ${count(total, "entry is", "entries are")} done and stay as they are.` : "";
  const empty = left ? `In the other ${left}, ${name} is empty.` : "";
  return [why, kept, empty].filter(Boolean).join(" ") + others;
}

/**
 * What the server still does for the newest version of a type. It asks again while something runs. `act` and
 * `setNews` belong to the page.
 */
export function TypeJobs({ project, api, type, jobs: first, act, setNews, onOver }) {
  const [jobs, setJobs] = useState(first);
  const [asked, setAsked] = useState(null);
  const shown = jobs.filter((job) => job.version === type.version || isOpen(job));
  const running = jobs.some(isOpen);
  const manages = project.permissions.includes("types.manage") && project.state === "active";

  useEffect(() => {
    if (!running) return;
    let current = true;
    const timer = setInterval(async () => {
      if (document.hidden) return;
      const { data } = await get(`${api}/jobs`);
      if (!current || !data) return;
      setJobs(data.jobs);
      if (!data.jobs.some(isOpen)) onOver();
    }, 2000);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [api, running, onOver]);

  async function change(job, what) {
    if (asked) return;
    setAsked(job.id);
    const wrong = await act("POST", `${api}/jobs/${job.id}/${what}`, {
      explain: ({ code }) => EXPLAIN[code],
      done: (data) => {
        setJobs((before) => before.map((other) => (other.id === data.id ? data : other)));
        return what === "stop" ? "The work is stopped. What was done stays." : "The work goes on.";
      },
    });
    setAsked(null);
    if (wrong) setNews({ tone: "danger", text: wrong });
  }

  if (!shown.length) return null;
  return (
    <SettingsGroup
      title={`Work for version ${type.version}`}
      description={
        running
          ? "Rushwork does this in the background. Editors can go on writing."
          : "Nothing that was finished is undone."
      }
    >
      {shown.map((job) => {
        const name = nameOf(job, type.fields);
        const field = type.fields.find(({ id }) => id === job.field_id)?.name ?? "the field";
        const [tone, state] = STATES[job.state] ?? [];
        const may =
          mayPublishTypes(project) &&
          job.problem !== "newer_version" &&
          (job.kind === "clean" || job.version === type.version);
        return (
          <div key={job.id} className="flex flex-col items-start gap-3">
            <div className="flex w-full flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
              <h3 className="font-medium wrap-anywhere">{name}</h3>
              <span role="status">
                {job.state === "running" ? (
                  <span className="inline-flex items-center gap-2">
                    <DotLoader />
                    Running
                  </span>
                ) : (
                  <Status tone={tone}>
                    {state}
                    {job.stopped_by && ` by ${job.stopped_by}`}
                    {job.stopped_by && job.ended_at && (
                      <>
                        {" "}
                        <When at={job.ended_at} inside />
                      </>
                    )}
                  </Status>
                )}
              </span>
            </div>
            <p className="max-w-[640px] text-muted">{wordsOf(job, field)}</p>
            {job.state === "running" && job.total > 0 && (
              <div
                role="progressbar"
                aria-label={name}
                aria-valuemin={0}
                aria-valuemax={job.total}
                aria-valuenow={Math.min(job.done + job.skipped, job.total)}
                className="h-1 w-full bg-selected"
              >
                {/* An attribute, because the page allows no inline styles. */}
                <svg aria-hidden="true" className="block h-full w-full fill-foreground">
                  <rect width={`${Math.min(1, (job.done + job.skipped) / job.total) * 100}%`} height="100%" />
                </svg>
              </div>
            )}
            {isOpen(job) && job.kind === "fill" && manages && (
              <Button
                size="compact"
                aria-label={`Stop: ${name}`}
                aria-disabled={Boolean(asked)}
                onClick={() => change(job, "stop")}
              >
                Stop
              </Button>
            )}
            {["failed", "stopped"].includes(job.state) && may && (
              <Button size="compact" aria-disabled={Boolean(asked)} onClick={() => change(job, "retry")}>
                {job.state === "failed" ? "Try again" : "Continue"}
              </Button>
            )}
          </div>
        );
      })}
    </SettingsGroup>
  );
}
