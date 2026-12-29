"use client";

import { useState } from "react";

import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import {
  CodeField,
  RecoveryCodeField,
  sixDigits,
  someCode,
  WRONG_CODE,
  WRONG_RECOVERY_CODE,
} from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { LinkButton } from "@/components/ui/link-button";

/** The second half of a sign-in. No session exists yet. */
export function CodeSteps({ onDone, onCancel }) {
  const [step, setStep] = useState("app");

  if (step === "over") {
    return (
      <>
        <Title arrived text="You have 5 minutes and 5 tries for a code. After several wrong codes, wait a few minutes.">
          Sign in again
        </Title>
        <Button variant="primary" onClick={onCancel}>
          Back to sign in
        </Button>
      </>
    );
  }

  const recovery = step === "recovery";
  const explain = (error) => {
    if (error.code === "attempt_over") setStep("over");
    if (error.code === "code_invalid") return recovery ? WRONG_RECOVERY_CODE : WRONG_CODE;
  };
  return (
    <>
      <Title
        text={
          recovery
            ? "One of the 10 codes you saved. Each works once."
            : "Open your authenticator app and type the 6 digits for Rushwork."
        }
      >
        {recovery ? "Use a recovery code" : "Enter your code"}
      </Title>
      <Form
        // A new form for the other kind of code, so nothing typed or refused stays behind.
        key={step}
        path={recovery ? "/auth/mfa/recovery-codes/verify" : "/auth/mfa/totp/verify"}
        tooMany="codes from your network"
        check={recovery ? someCode : sixDigits}
        explain={explain}
        onDone={onDone}
      >
        <FormField as={recovery ? RecoveryCodeField : CodeField} name="code" autoFocus />
        <SubmitButton working="Checking...">Continue</SubmitButton>
      </Form>
      <div className="flex flex-wrap justify-between gap-x-6 gap-y-3">
        <LinkButton onClick={() => setStep(recovery ? "app" : "recovery")}>
          {recovery ? "Use the authenticator app" : "Use a recovery code"}
        </LinkButton>
        <LinkButton onClick={onCancel}>Cancel sign-in</LinkButton>
      </div>
    </>
  );
}
