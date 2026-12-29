"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";

import { NewAppSecret, useNewApp } from "@/components/auth/new-app";
import { RecoveryCodes, SAVE_CODES } from "@/components/auth/recovery-codes";
import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import { CodeField, PasswordField, sixDigits, WRONG_CODE } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { LinkButton } from "@/components/ui/link-button";
import { Note } from "@/components/ui/note";
import { generalProblem } from "@/lib/problems";
import { useSignOut } from "@/lib/sign-out";

/** For somebody who must use two-step codes. Nothing else opens until they are on. */
export function ProtectFlow({ site }) {
  const { app, problem, again } = useNewApp();
  const router = useRouter();
  const [codes, setCodes] = useState(null);
  const [over, setOver] = useState(false);
  const [leaving, signOut] = useSignOut();

  if (codes) {
    return (
      <SignedOut site={site} stop={9}>
        <Title arrived text={SAVE_CODES.text}>
          {SAVE_CODES.title}
        </Title>
        <RecoveryCodes codes={codes} onSaved={() => window.location.replace("/")} />
      </SignedOut>
    );
  }

  let step;
  if (problem?.code === "step_up_required") {
    step = (
      <>
        <p>You signed in more than 10 minutes ago. Type your password again to go on.</p>
        <Form
          path="/auth/step-up"
          explain={(error) => error.code === "sign_in_failed" && "This password is not right."}
          onDone={again}
        >
          <FormField as={PasswordField} label="Password" name="password" />
          <SubmitButton working="Checking...">Continue</SubmitButton>
        </Form>
      </>
    );
  } else if (problem || over) {
    step = (
      <>
        <Note role="alert" tone="danger">
          {over
            ? "Five wrong codes, or half an hour is over. Start again with a new QR code."
            : generalProblem(problem).text}
        </Note>
        <Button
          variant="primary"
          onClick={() => {
            if (problem?.code === "not_signed_in") return router.refresh();
            setOver(false);
            again();
          }}
        >
          {over ? "Get a new QR code" : "Try again"}
        </Button>
      </>
    );
  } else {
    step = (
      <>
        <section className="flex flex-col gap-4">
          <div>
            <h2 className="text-lg leading-[1.4] font-medium">1. Add Rushwork to your app</h2>
            <p className="text-muted">Scan this with any authenticator app, or copy the key into it.</p>
          </div>
          <NewAppSecret app={app} />
        </section>
        <section className="flex flex-col gap-4">
          <h2 className="text-lg leading-[1.4] font-medium">2. Type the code it shows</h2>
          <Form
            path="/auth/mfa/totp/confirm"
            check={sixDigits}
            explain={(error) => {
              if (error.code === "attempt_over") setOver(true);
              if (error.code === "code_invalid") return WRONG_CODE;
            }}
            onDone={(data) => setCodes(data.recovery_codes)}
          >
            <FormField as={CodeField} name="code" />
            <SubmitButton working="Turning on...">Turn on two-step codes</SubmitButton>
          </Form>
        </section>
      </>
    );
  }

  return (
    <SignedOut site={site} stop={7}>
      <Title text="The owner of an installation needs two-step codes. It takes about a minute.">
        Protect this account
      </Title>
      {step}
      <p className="text-muted">
        No phone with you?{" "}
        <LinkButton onClick={signOut}>{leaving === "leaving" ? "Signing out..." : "Sign out"}</LinkButton>
        {leaving === "failed" && <span role="alert"> This did not work. Try again.</span>}
      </p>
    </SignedOut>
  );
}
