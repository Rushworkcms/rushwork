"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { CheckEmail } from "@/components/auth/check-email";
import { Expired } from "@/components/auth/expired";
import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import { Field, PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { TextLink } from "@/components/ui/text-link";
import { forgetLinkToken, linkToken, useLinkState } from "@/lib/link-token";

export function ForgotFlow({ site }) {
  const router = useRouter();
  const [sent, setSent] = useState(null);
  if (sent) {
    return (
      <SignedOut site={site} stop={5}>
        <CheckEmail
          {...sent}
          text={`If an account uses ${sent.email}, a reset link is on its way. It works once, for 30 minutes.`}
          path="/auth/password/forgot"
          back="Back to sign in"
          onBack={() => router.push("/sign-in")}
        />
      </SignedOut>
    );
  }
  return (
    <SignedOut site={site} stop={3}>
      <Title text="We send you a link to choose a new one.">Reset your password</Title>
      <Form
        path="/auth/password/forgot"
        tooMany="reset links from your network"
        onDone={(data, { email }) => setSent({ email: email.trim(), slow: data.mail_is_slow })}
      >
        <FormField as={Field} label="Email" name="email" type="email" autoComplete="username" />
        <SubmitButton working="Sending...">Send reset link</SubmitButton>
      </Form>
      <p>
        <TextLink href="/sign-in">Back to sign in</TextLink>
      </p>
    </SignedOut>
  );
}

export function ResetFlow({ site }) {
  const [state, setState] = useLinkState();
  if (state === "expired") {
    return (
      <SignedOut site={site} stop={1}>
        <Expired href="/forgot-password">Request a new link</Expired>
      </SignedOut>
    );
  }
  if (state === "done") {
    return (
      <SignedOut site={site} stop={9}>
        <Title arrived text="You are signed out on every device.">
          Your password is changed
        </Title>
        <Button asChild variant="primary">
          <Link href="/sign-in">Sign in</Link>
        </Button>
      </SignedOut>
    );
  }
  return (
    <SignedOut site={site} stop={7}>
      <Title text="Saving it signs you out on every device.">Choose a new password</Title>
      <Form
        path="/auth/password/reset"
        extra={() => ({ token: linkToken() })}
        tooMany="tries from your network"
        explain={(error) => {
          if (error.code === "link_invalid") setState("expired");
        }}
        onDone={() => {
          forgetLinkToken();
          setState("done");
        }}
      >
        <FormField as={PasswordField} label="New password" name="password" isNew />
        <SubmitButton working="Saving...">Save new password</SubmitButton>
      </Form>
    </SignedOut>
  );
}
