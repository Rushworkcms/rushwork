"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { ApiHeader } from "@/components/project/api-header";
import { Section } from "@/components/layout/page";
import { CopyRow } from "@/components/ui/copy-row";
import { Facts } from "@/components/ui/facts";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Select } from "@/components/ui/select";
import { Status } from "@/components/ui/status";
import { count } from "@/lib/count";
import { addressOf, ask, passes } from "@/lib/explorer";
import { wrongParameter } from "@/lib/explorer-problems";
import { languageName } from "@/lib/languages";

const ROW =
  "block rounded-md px-2 py-2.5 text-muted transition-colors duration-[120ms] hover:bg-subtle hover:text-foreground aria-[current=page]:bg-subtle aria-[current=page]:text-foreground";
/** More than this makes a browser slow and nobody reads it. */
const SHOWN = 100_000;

const LABELS = {
  type: "Content type",
  entry: "Address or ID of the entry",
  id: "ID of the file",
  language: "Language",
  fields: "Fields",
  sort: "Order",
  page: "Page",
  per_page: "Entries on a page",
  include: "Levels of linked entries",
};
const EMPTY = {
  entry: "Type the address or the ID of an entry.",
  id: "Type the ID of a file. It is in every entry that shows the file.",
};
const RESULTS = {
  200: "the request worked",
  403: "refused",
  404: "not found",
  422: "a parameter is wrong",
  429: "too many requests",
};

function Addresses({ base, addresses, current }) {
  const router = useRouter();
  const to = (id) => `${base}/explorer?address=${id}`;
  return (
    <>
      <nav
        aria-label="Addresses"
        className="flex flex-col border-t border-r py-4 pr-3 pl-[calc(var(--edge)-8px)] @max-4xl:hidden"
      >
        <h2 className="px-2 pt-1 pb-1.5 text-xs text-muted">Read content</h2>
        {addresses.map(({ id, name, path }) => (
          <Link
            key={id}
            href={to(id)}
            scroll={false}
            aria-current={id === current.id ? "page" : undefined}
            className={ROW}
          >
            <span className="block font-medium">{name}</span>
            <span className="block font-mono text-sm wrap-anywhere">GET {path}</span>
          </Link>
        ))}
        <h2 className="px-2 pt-4 pb-1.5 text-xs text-muted">Change content</h2>
        <Link href="/docs/build/apps" className={ROW}>
          Only with an app. See the documentation
        </Link>
      </nav>
      <div className="border-t px-edge pt-5 pb-5 @4xl:hidden">
        <Select
          label="Address"
          name="address"
          options={addresses.map(({ id, name, path }) => [id, `${name}: GET ${path}`])}
          value={current.id}
          onChange={(event) => router.push(to(event.target.value), { scroll: false })}
        />
      </div>
    </>
  );
}

function Parameter({ parameter, types, languages }) {
  const { name, required, least, most, usual } = parameter;
  const label = LABELS[name] ?? name;
  if (name === "type") return <Select label={label} name={name} options={types.map(({ key, name }) => [key, name])} />;
  if (name === "language") {
    const options = languages.map(({ code, main }) =>
      main ? ["", `${languageName(code)}, the main one`] : [code, languageName(code)],
    );
    return <Select label={label} name={name} options={options} />;
  }
  const range = least !== undefined && most !== undefined;
  return (
    <FormField
      as={Field}
      label={`${label}${range ? `, ${least} to ${most}` : required ? "" : ", optional"}`}
      name={name}
      defaultValue={usual ?? ""}
      inputMode={range ? "numeric" : undefined}
      spellCheck={false}
      autoCapitalize="none"
    />
  );
}

function Answer({ answer, environment, answers }) {
  if (!answer) {
    return (
      <Part title="Answer">
        <p role="status" className="text-muted">
          Nothing was sent yet.
        </p>
      </Part>
    );
  }
  const { status, took, bytes, number, body, text = "", address, wrong } = answer;
  const works = status === 200;
  const seconds = body?.error?.retry_after_seconds;
  const problem =
    status === 0
      ? "Check your connection and try again."
      : (wrong ??
        (seconds
          ? `Try again in ${count(seconds, "second")}.`
          : (answers.find(([one]) => one === String(status))?.[1] ?? "Something went wrong on our side. Try again.")));
  return (
    <>
      <Part
        title="Answer"
        side={
          <div role="status">
            <Status tone={works ? "success" : "danger"}>
              {status ? `${status}, ${RESULTS[status] ?? "the request did not work"}` : "The server did not answer"}
            </Status>
          </div>
        }
      >
        <Facts
          rows={[
            ...(works
              ? [
                  ["Took", `${took} ms`],
                  ["Size", bytes < 1000 ? count(bytes, "byte") : `${(bytes / 1000).toFixed(1)} kB`],
                ]
              : [["What is wrong", problem]]),
            ...(number
              ? [
                  [
                    "Request number",
                    <code key="number" className="font-mono text-sm">
                      {number}
                    </code>,
                  ],
                ]
              : []),
          ]}
        />
        {text && (
          <pre
            tabIndex={0}
            role="group"
            aria-label="Answer of the server"
            className="mt-4 max-h-[560px] overflow-auto rounded-md bg-subtle px-4 py-3.5 font-mono text-sm leading-[1.6]"
          >
            {text.slice(0, SHOWN)}
          </pre>
        )}
        {text.length > SHOWN && (
          <p className="mt-2 text-sm text-muted">
            This is the beginning. The answer is too long to show all of it here, and the command below gets everything.
          </p>
        )}
      </Part>
      {works && (
        <Part title="The same from your own program">
          <CopyRow
            name="Command"
            text={`With a key of ${environment} in RUSHWORK_KEY.`}
            value={`curl "${window.location.origin}${address}" --header "Authorization: Bearer $RUSHWORK_KEY"`}
          />
        </Part>
      )}
    </>
  );
}

function Part({ title, side, children }) {
  return (
    <Section>
      <div className="px-edge py-5 md:py-6 @4xl:pl-8">
        <div className="mb-4 flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1">
          <h2 className="text-lg leading-[1.4] font-medium">{title}</h2>
          {side}
        </div>
        {children}
      </div>
    </Section>
  );
}

/** Everything about one address. The page gives it a new key for each, so no value of another one stays. */
function Request({ project, environment, archived, types, languages, current, pass }) {
  const { path, text, parameters, answers } = current;
  const [values, setValues] = useState({});
  const [answer, setAnswer] = useState(null);
  const needsType = parameters.some(({ name }) => name === "type");
  const fitting = types.filter(({ kind }) => kind === (path.startsWith("/single/") ? "single" : "collection"));
  const known = { ...(needsType && { type: fitting[0]?.key }), ...values };

  async function request(values) {
    const address = addressOf(current, values);
    let answer;
    for (const lastTry of [false, true]) {
      const { pass: text, error } = await pass.get();
      if (error) return { error };
      answer = await ask(address, text);
      // It ended meanwhile. A new one also asks again whether this person may still read here.
      if (answer.status !== 401 || lastTry) break;
      pass.forget();
    }
    const type = types.find(({ key }) => key === values.type);
    const problem = answer.status === 422 && wrongParameter(answer.body?.error?.fields, values, type, parameters);
    setAnswer({ ...answer, address, wrong: problem?.long });
    return problem ? { error: { code: "invalid_fields", problem } } : { data: answer };
  }

  const closed = archived
    ? `This environment is archived, so it answers nothing.`
    : project.state !== "active"
      ? "This project is archived, so it answers nothing."
      : null;
  const missing = needsType && fitting.length === 0;
  return (
    <div className="min-w-0">
      <Section>
        <div className="px-edge py-5 md:py-6 @4xl:pl-8">
          <h2 className="font-mono text-md wrap-anywhere">GET {addressOf(current, known).split("?")[0]}</h2>
          <p className="mt-1.5 max-w-[640px] text-muted">
            {text}. Rushwork signs this page in for 10 minutes, for published content of {environment} only. You never
            paste a key.
          </p>
        </div>
      </Section>
      <Part title={parameters.length ? "Parameters" : "Request"}>
        {closed || missing ? (
          <p className="text-muted">
            {closed ??
              (environment === "development"
                ? "This project has no content type of this kind yet."
                : `No content type of this kind is released to ${environment} yet, so there is nothing to read.`)}
          </p>
        ) : (
          <Form
            request={request}
            tooMany="requests"
            check={(values) => {
              const empty = parameters.find(({ name, required }) => required && !values[name]?.trim());
              return empty && { name: empty.name, text: EMPTY[empty.name] ?? "Type a value." };
            }}
            explain={({ problem }) => problem && { name: problem.name, text: problem.short }}
            onDone={() => {}}
          >
            {parameters.length > 0 && (
              <div
                className="grid items-start gap-x-5 gap-y-4 @xl:grid-cols-2"
                onChange={({ target }) => setValues({ ...values, [target.name]: target.value })}
              >
                {parameters.map((parameter) => (
                  <Parameter key={parameter.name} parameter={parameter} types={fitting} languages={languages} />
                ))}
              </div>
            )}
            <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
              <SubmitButton working="Sending...">Send request</SubmitButton>
              <span className="text-muted">Needs the right to read content.</span>
            </div>
          </Form>
        )}
      </Part>
      <Answer answer={answer} environment={environment} answers={answers} />
      <Part title="Possible answers">
        <Facts narrow rows={answers} />
      </Part>
    </div>
  );
}

/** `types` are those of the environment, with the keys of their fields. `addresses` come from the description of the server. */
export function Explorer({ project, base, addresses, current, ...rest }) {
  const { environment } = rest;
  const [pass] = useState(() => passes(base, environment));
  return (
    <>
      <ApiHeader project={project} base={base} current="explorer" />
      <div className="grid flex-1 content-start @4xl:grid-cols-[296px_minmax(0,1fr)] @4xl:content-stretch">
        <Addresses base={base} addresses={addresses} current={current} />
        <Request key={current.id} project={project} current={current} pass={pass} {...rest} />
      </div>
    </>
  );
}
