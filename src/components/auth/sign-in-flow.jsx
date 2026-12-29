"use client";

import { useState } from "react";

import { CodeSteps } from "@/components/auth/code-steps";
import { OtherWays } from "@/components/auth/other-ways";
import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import { Field, PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Note } from "@/components/ui/note";
import { TextLink } from "@/components/ui/text-link";

/** `codeFirst` and `problem` are for somebody who comes back from a provider. */
export function SignInFlow({ site, ended, next, codeFirst, problem }) {
  const [away, setAway] = useState(ended);
  const [codeNeeded, setCodeNeeded] = useState(codeFirst);
  const [cancelled, setCancelled] = useState(false);

  function enter() {
    // A full load, so nothing from before the sign-in stays in the memory of the page.
    // An invitation keeps its token after the # sign, where no server sees it.
    window.location.replace(next === "/invitation" ? next + window.location.hash : next);
    return "leaving";
  }

  if (away) {
    return (
      <SignedOut site={site} stop={1}>
        <Title text="Your session has ended. Sign in to continue where you stopped.">You were signed out</Title>
        <Button variant="primary" onClick={() => setAway(false)}>
          Sign in
        </Button>
      </SignedOut>
    );
  }

  if (codeNeeded) {
    return (
      <SignedOut site={site} stop={7}>
        <CodeSteps
          onDone={enter}
          onCancel={() => {
            setCancelled(true);
            setCodeNeeded(false);
          }}
        />
      </SignedOut>
    );
  }

  const wrong = (
    <>
      Email or password is incorrect. After several tries, sign-in pauses for a while. You can wait or{" "}
      <TextLink href="/forgot-password">reset your password</TextLink>.
    </>
  );
  return (
    <SignedOut site={site}>
      <Title arrived={ended || cancelled} text="Use your Rushwork account.">
        Sign in
      </Title>
      {problem && !cancelled && (
        <Note role="alert" tone="danger">
          {problem}
        </Note>
      )}
      <Form
        path="/auth/login"
        tooMany="sign-ins from your network"
        explain={(error) => error.code === "sign_in_failed" && wrong}
        onDone={(data) => (data.code_needed ? setCodeNeeded(true) : enter())}
      >
        <FormField as={Field} label="Email" name="email" type="email" autoComplete="username" />
        <FormField
          as={PasswordField}
          label="Password"
          name="password"
          side={
            <TextLink href="/forgot-password" className="text-sm">
              Forgot password?
            </TextLink>
          }
        />
        <SubmitButton working="Signing in...">Sign in</SubmitButton>
      </Form>
      <OtherWays site={site} next={next} onDone={enter} />
      {site.registration_open && (
        <p className="text-muted">
          New here?{" "}
          <TextLink href="/register" className="text-foreground">
            Create an account
          </TextLink>
        </p>
      )}
    </SignedOut>
  );
}
