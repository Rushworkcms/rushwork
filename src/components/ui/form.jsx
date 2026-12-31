"use client";

import { createContext, useContext, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useRouter } from "next/navigation";

import { Button } from "@/components/ui/button";
import { DotLoader } from "@/components/ui/dot-loader";
import { Note } from "@/components/ui/note";
import { send } from "@/lib/api-client";
import { fieldProblems, generalProblem } from "@/lib/problems";

const FormState = createContext({});

const COUNT = ["", "One thing needs", "Two things need", "Three things need", "Four things need"];

/**
 * Sends the fields as JSON and shows what the server says. What was typed always stays.
 * `explain(error)` can return its own text for an error, or `{ name, text }` to show it at a field.
 * `request(values)` sends in its own way instead of `method` and `path`, and returns `{ data }` or `{ error }`.
 * `extra()` adds values that are not fields, and `prepare(values)` changes them before they are sent.
 * `words` are the texts of this form for its field problems. `check(values)` can return `{ name, text }` before anything is sent.
 */
export function Form({
  method = "POST",
  path,
  request,
  extra,
  prepare,
  words,
  onDone,
  explain,
  check,
  tooMany,
  onChange,
  className = "gap-5",
  children,
}) {
  const router = useRouter();
  const form = useRef(null);
  const [pending, setPending] = useState(false);
  const [problem, setProblem] = useState(null);
  const [fields, setFields] = useState([]);

  async function submit(event) {
    event.preventDefault();
    if (pending) return;
    const values = { ...Object.fromEntries(new FormData(form.current)), ...extra?.() };
    const unfinished = check?.(values);
    if (unfinished) return show([unfinished], null);
    setPending(true);
    const { data, error } = await (request?.(values) ?? send(method, path, prepare ? prepare(values) : values));

    if (!error) {
      // `onDone` returns "leaving" when it loads another page. The button then waits until that page is there.
      if (onDone(data, values) === "leaving") return;
      setPending(false);
      setProblem(null);
      setFields([]);
      return;
    }
    // The layout decides where to go once the session is gone.
    if (error.code === "not_signed_in" && !explain?.(error)) return router.refresh();

    const own = explain?.(error);
    const wrong = own?.name ? [own] : fieldProblems(error.fields, words);
    show(wrong, wrong.length ? null : own ? { text: own } : generalProblem(error, tooMany));
  }

  function show(wrong, general) {
    flushSync(() => {
      setPending(false);
      setFields(wrong);
      setProblem(general);
    });
    const target = wrong.length > 1 ? "[data-summary]" : wrong.length ? `[name="${wrong[0].name}"]` : null;
    if (target) form.current?.querySelector(target)?.focus();
    // A long form is sent from its end, and the text stands at its start.
    else form.current?.querySelector("[data-problem]")?.scrollIntoView({ block: "nearest" });
  }

  return (
    // `method` is for the moment before the page is ready: without it, the browser would put the fields in the address.
    <form
      ref={form}
      method="post"
      noValidate
      onSubmit={submit}
      onChange={onChange}
      className={`flex flex-col ${className}`}
    >
      <FormState value={{ pending, fields }}>
        {problem?.text && (
          <div data-problem className="scroll-my-4">
            <Note role="alert" tone={problem.wait ? "wait" : "danger"}>
              {problem.text}
            </Note>
          </div>
        )}
        {fields.length > 1 && (
          <div data-summary tabIndex={-1} className="flex flex-col gap-2 border-y py-4 outline-none">
            <Note role="alert" tone="danger">
              <span className="font-medium">{COUNT[fields.length] ?? "Several things need"} fixing</span>
            </Note>
            <ul className="flex flex-col gap-2 pl-[26px]">
              {fields.map(({ name, short }) => (
                <li key={name}>
                  <a
                    href={`#${name}`}
                    onClick={(event) => {
                      event.preventDefault();
                      form.current?.querySelector(`[name="${name}"]`)?.focus();
                    }}
                    className="rounded-md underline decoration-control underline-offset-[3px] hover:decoration-foreground"
                  >
                    {short}
                  </a>
                </li>
              ))}
            </ul>
          </div>
        )}
        {children}
      </FormState>
    </form>
  );
}

/** The problem of one field, for `problem={useProblem("email")}`. */
export function useProblem(name) {
  return useContext(FormState).fields?.find((field) => field.name === name)?.text;
}

/** Wraps `Field` or `PasswordField` and gives it its problem. */
export function FormField({ as: Component, ...props }) {
  return <Component problem={useProblem(props.name)} {...props} />;
}

/** Keeps its width, says what is happening and ignores further clicks. Focus stays on it. */
export function SubmitButton({ children, working, variant = "primary", className = "" }) {
  const { pending } = useContext(FormState);
  return (
    <Button type="submit" variant={variant} aria-disabled={pending} className={`grid ${className}`}>
      <span className={`col-start-1 row-start-1 ${pending ? "invisible" : ""}`}>{children}</span>
      <span className={`col-start-1 row-start-1 inline-flex items-center gap-2 ${pending ? "" : "invisible"}`}>
        <DotLoader />
        {working}
      </span>
    </Button>
  );
}
