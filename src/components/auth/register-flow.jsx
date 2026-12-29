"use client";

import { useState } from "react";
import Link from "next/link";

import { CheckEmail } from "@/components/auth/check-email";
import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import { Field, PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { TextLink } from "@/components/ui/text-link";

export function RegisterFlow({ site }) {
  const [open, setOpen] = useState(site.registration_open);
  const [sent, setSent] = useState(null);

  if (!open) {
    return (
      <SignedOut site={site} stop={1}>
        <Title text="This installation does not allow new accounts without one. Ask someone who runs a project here to invite you.">
          You need an invitation
        </Title>
        <Button asChild>
          <Link href="/sign-in">Back to sign in</Link>
        </Button>
      </SignedOut>
    );
  }
  if (sent) {
    return (
      <SignedOut site={site} stop={5}>
        <CheckEmail
          {...sent}
          text={`We sent a message to ${sent.email}. Open its link within 24 hours to finish.`}
          path="/auth/email/resend-verification"
          back="Use another address"
          onBack={() => setSent(null)}
        />
      </SignedOut>
    );
  }
  return (
    <SignedOut site={site} stop={3}>
      <Title text="One account works for every project you join.">Create your account</Title>
      <Form
        path="/auth/register"
        tooMany="new accounts from your network"
        explain={(error) => {
          if (error.code === "registration_closed") setOpen(false);
        }}
        onDone={(data, { email }) => setSent({ email: email.trim(), slow: data.mail_is_slow })}
      >
        <FormField as={Field} label="Name" name="name" autoComplete="name" />
        <FormField as={Field} label="Email" name="email" type="email" autoComplete="username" />
        <FormField as={PasswordField} label="Password" name="password" isNew />
        <SubmitButton working="Creating account...">Create account</SubmitButton>
      </Form>
      <p className="text-muted">
        Already have an account?{" "}
        <TextLink href="/sign-in" className="text-foreground">
          Sign in
        </TextLink>
      </p>
    </SignedOut>
  );
}
