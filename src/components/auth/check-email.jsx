"use client";

import { useState } from "react";

import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import { DotLoader } from "@/components/ui/dot-loader";
import { Note } from "@/components/ui/note";
import { send } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

/** After a form that sends an email. The words are the same whether the address has an account or not. */
export function CheckEmail({ text, email, path, slow, back, onBack }) {
  const [state, setState] = useState({ slow });
  const [pending, setPending] = useState(false);

  async function again() {
    if (pending) return;
    setPending(true);
    const { data, error } = await send("POST", path, { email });
    setPending(false);
    setState(
      error ? { problem: generalProblem(error, "tries from your network") } : { sent: true, slow: data.mail_is_slow },
    );
  }

  return (
    <>
      <Title arrived text={text}>
        Check your email
      </Title>
      <div role="status" className="flex flex-col gap-3 empty:hidden">
        {state.sent && <Note tone="success">Sent again. Only the newest link works.</Note>}
        {state.problem && <Note tone={state.problem.wait ? "wait" : "danger"}>{state.problem.text}</Note>}
        {state.slow && (
          <Note tone="wait">
            Email from this installation is slow right now. We keep trying, so you do not need to ask again.
          </Note>
        )}
      </div>
      {!state.slow && (
        <p className="text-muted">Nothing after a few minutes? Look in the spam folder, then send it again.</p>
      )}
      <div className="flex flex-wrap gap-3">
        {!state.slow && (
          <Button aria-disabled={pending} onClick={again} className="min-w-[148px]">
            {pending && <DotLoader />}
            {pending ? "Sending..." : "Send it again"}
          </Button>
        )}
        <Button onClick={onBack}>{back}</Button>
      </div>
    </>
  );
}
