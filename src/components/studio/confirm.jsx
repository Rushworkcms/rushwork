"use client";

import { useState } from "react";
import Link from "next/link";

import { BackLink, PageHeader, SettingsGroup } from "@/components/layout/page";
import { ActionButton } from "@/components/ui/action-button";
import { Button } from "@/components/ui/button";
import { CodeField, PasswordField, RecoveryCodeField, sixDigits, someCode } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { LinkButton } from "@/components/ui/link-button";
import { send } from "@/lib/api-client";
import { askDevice, deviceProblem } from "@/lib/ways-in";

/** `back` is the page this was asked from. Without it, that is the security page. */
export function Confirm({ to, back, withCode, withPasskey }) {
  const [recovery, setRecovery] = useState(false);

  async function withDevice() {
    const { credential, error } = await askDevice("get", "/auth/passkeys/step-up/start");
    if (error) return deviceProblem(error);
    const answer = await send("POST", "/auth/passkeys/step-up", { credential });
    if (answer.error) return deviceProblem(answer.error);
    window.location.replace(to);
  }

  return (
    <>
      <BackLink href={back ?? "/account/security"}>{back ? "Back without a change" : "All security settings"}</BackLink>
      <PageHeader
        title="Confirm that it is you"
        description={`${back ? "This step can stop websites or close a project" : "This change affects how you sign in"}, so we ask again. You are not asked again for 10 minutes.`}
      />
      <SettingsGroup
        title={withCode ? "Password and code" : "Password"}
        description={withCode ? "The same two you sign in with." : "The one you sign in with."}
      >
        <div className="max-w-[480px]">
          <Form
            path="/auth/step-up"
            check={withCode ? (recovery ? someCode : sixDigits) : undefined}
            explain={(error) =>
              error.code === "sign_in_failed" &&
              (withCode
                ? "The password or the code is not right. A code works once, so wait for the next one if you just used it."
                : "This password is not right.")
            }
            onDone={() => {
              window.location.replace(to);
              return "leaving";
            }}
          >
            <FormField as={PasswordField} label="Password" name="password" autoFocus />
            {withCode && (
              <div className="flex flex-col items-start gap-3">
                <FormField key={recovery} as={recovery ? RecoveryCodeField : CodeField} name="code" />
                <LinkButton onClick={() => setRecovery(!recovery)}>
                  {recovery ? "Use the authenticator app" : "Use a recovery code"}
                </LinkButton>
              </div>
            )}
            <div className="flex flex-wrap gap-3">
              <SubmitButton working="Checking...">Continue</SubmitButton>
              <Button asChild>
                <Link href={back ?? "/account/security"}>Cancel</Link>
              </Button>
            </div>
          </Form>
        </div>
      </SettingsGroup>
      {withPasskey && (
        <SettingsGroup
          title="Or a passkey"
          description={withCode ? "In place of the password and the code." : "In place of the password."}
        >
          <div className="max-w-[480px] [&_button]:max-md:w-full">
            <ActionButton run={withDevice} working="Waiting for your device..." className="md:self-start">
              Use a passkey
            </ActionButton>
          </div>
        </SettingsGroup>
      )}
    </>
  );
}
