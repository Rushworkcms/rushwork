"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";

import { BackLink, PageHeader, Section, SettingsGroup } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { confirmAt } from "@/lib/confirm";
import { count } from "@/lib/count";
import { perMinute as number, wholeNumber } from "@/lib/key-limits";
import { sizeText } from "@/lib/media";
import { leaveNews } from "@/lib/news";

const LIST = "/installation/projects";

const allows = (limit) => (limit === null ? "The server has no limit." : `The server allows ${number(limit)}.`);

/** `most` is the highest number that the server takes, and `news` what the project may do then. */
const FIELDS = {
  websites: {
    label: "Websites",
    most: 500,
    hint: ({ websites }, server) => `Uses ${number(websites.used)}. ${allows(server)}`,
    news: (limit) => `have ${count(limit, "website")}`,
  },
  keys: {
    label: "API keys",
    most: 500,
    hint: ({ keys }, server) => `Uses ${number(keys.used)}. ${allows(server)}`,
    news: (limit) => `have ${count(limit, "working API key")}`,
  },
  storage_gb: {
    label: "Storage in GB",
    most: 1_000_000,
    hint: ({ storage }, server) =>
      `Uses ${sizeText(storage.used)}. ${server === null ? allows(server) : `The server allows ${number(server)} GB.`}`,
    news: (limit) => `store ${number(limit)} GB`,
  },
  per_minute: {
    label: "Requests a minute",
    most: 1_000_000,
    hint: ({ requests: { busiest_minute } }, server) =>
      `${busiest_minute ? `Busiest minute: about ${number(busiest_minute)}.` : "No requests yet."} ${allows(server)}`,
    news: (limit) => `get ${number(limit)} ${limit === 1 ? "request" : "requests"} a minute`,
  },
  jobs: {
    label: "Work at the same time",
    most: 100,
    hint: (_, server) => allows(server),
    news: (limit) => `do ${count(limit, "thing")} at the same time`,
  },
};
const NAMES = Object.keys(FIELDS);
const range = (name) => `Enter a whole number from 1 to ${number(FIELDS[name].most)}, or leave the field empty.`;
const WORDS = Object.fromEntries(
  NAMES.map((name) => [name, { out_of_range: [range(name), `Check the number at ${FIELDS[name].label}`] }]),
);

function wrongNumber(values) {
  const name = NAMES.find((name) => {
    const limit = wholeNumber(values[name]);
    return values[name].trim() && !(limit >= 1 && limit <= FIELDS[name].most);
  });
  return name && { name, text: range(name) };
}

function newsOf(name, own) {
  const chosen = NAMES.filter((name) => own[name] !== null);
  if (!chosen.length) return `${name} uses the values of the server for everything.`;
  const list = new Intl.ListFormat("en-GB").format(chosen.map((name) => FIELDS[name].news(own[name])));
  const rest = chosen.length < NAMES.length ? " Everything else uses the values of the server." : "";
  return `${name} may ${list}.${rest}`;
}

export function ProjectLimits({ slug, name, usage, own, server }) {
  const router = useRouter();
  const fields = (names) => (
    <div className="flex max-w-[480px] flex-col gap-5">
      {names.map((name) => (
        <FormField
          key={name}
          as={Field}
          label={FIELDS[name].label}
          name={name}
          hint={FIELDS[name].hint(usage, server[name])}
          inputMode="numeric"
          defaultValue={own[name] ?? ""}
        />
      ))}
    </div>
  );
  return (
    <>
      <BackLink href={LIST}>Projects on this server</BackLink>
      <PageHeader
        title={`Limits of ${name}`}
        description="They count at once. Going below what is used stops nothing that works, only new things."
      />
      <Form
        method="PATCH"
        path={`${LIST}/${slug}/limits`}
        className="gap-0"
        words={WORDS}
        check={wrongNumber}
        prepare={(values) => Object.fromEntries(NAMES.map((name) => [name, wholeNumber(values[name])]))}
        explain={(error) => {
          if (error.code === "step_up_required") window.location.assign(confirmAt(`${LIST}/${slug}/limits`));
        }}
        onDone={(saved) => {
          leaveNews(newsOf(saved.name, saved.own));
          router.push(LIST);
          router.refresh();
          return "leaving";
        }}
      >
        <SettingsGroup title="Things" description="An empty field uses the value of the server.">
          {fields(["websites", "keys", "storage_gb"])}
        </SettingsGroup>
        <SettingsGroup title="Speed" description="So that one project cannot slow down the others.">
          {fields(["per_minute", "jobs"])}
        </SettingsGroup>
        <Section>
          <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
            <SubmitButton working="Saving...">Save limits</SubmitButton>
            <Button asChild>
              <Link href={LIST}>Cancel</Link>
            </Button>
          </div>
        </Section>
      </Form>
    </>
  );
}
