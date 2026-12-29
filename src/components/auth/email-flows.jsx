"use client";

import Link from "next/link";

import { Expired } from "@/components/auth/expired";
import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import { PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { forgetLinkToken, linkToken, useLinkState } from "@/lib/link-token";

const token = () => ({ token: linkToken() });

function Result({ site, title, text, href, button }) {
  return (
    <SignedOut site={site} stop={9}>
      <Title arrived text={text}>
        {title}
      </Title>
      <Button asChild variant="primary">
        <Link href={href}>{button}</Link>
      </Button>
    </SignedOut>
  );
}

/** Opening the link changes nothing. Only the form does, so a mail scanner cannot use it up. */
export function ConfirmFlow({ site, signedIn }) {
  const [state, setState] = useLinkState();
  if (state === "done") {
    const next = signedIn ? { href: "/", button: "Continue" } : { href: "/sign-in", button: "Sign in" };
    return <Result site={site} title="Your account is ready" text="Your email is confirmed." {...next} />;
  }
  if (state === "expired") {
    return (
      <SignedOut site={site} stop={1}>
        <Expired
          href={signedIn ? "/account/profile" : "/register"}
          text="It was already used, or its time ran out. If your email is confirmed already, just sign in."
        >
          {signedIn ? "Go to your profile" : "Create an account"}
        </Expired>
        {!signedIn && (
          <Button asChild>
            <Link href="/sign-in">Sign in</Link>
          </Button>
        )}
      </SignedOut>
    );
  }
  return (
    <SignedOut site={site} stop={7}>
      <Title text="Type the password you chose when you created the account. It shows that the account and this address are both yours.">
        Confirm your email
      </Title>
      <Form
        path="/auth/email/verify"
        extra={token}
        tooMany="tries for this link"
        explain={(error) => {
          if (error.code === "link_invalid") setState("expired");
          if (error.code === "sign_in_failed") return "This is not the password you chose. Try again.";
        }}
        onDone={() => {
          forgetLinkToken();
          setState("done");
        }}
      >
        <FormField as={PasswordField} label="Password" name="password" />
        <SubmitButton working="Confirming...">Confirm email</SubmitButton>
      </Form>
      <p className="text-muted">You did not create an account? Close this page and nothing happens.</p>
    </SignedOut>
  );
}

export function ChangeEmailFlow({ site }) {
  const [state, setState] = useLinkState();
  if (state === "done") {
    return (
      <Result
        site={site}
        title="Your email is changed"
        text="Use the new address the next time you sign in. Your other devices are signed out."
        href="/account/profile"
        button="Go to your profile"
      />
    );
  }
  if (state === "expired") {
    return (
      <SignedOut site={site} stop={1}>
        <Expired
          href="/account/profile"
          text="It was already used or stopped, its time ran out, or it belongs to another account. Your address stays as it is."
        >
          Go to your profile
        </Expired>
      </SignedOut>
    );
  }
  return (
    <SignedOut site={site} stop={7}>
      <Title text="From then on, you sign in with the address that received this link.">Use your new email?</Title>
      <Form
        path="/auth/email/change/confirm"
        extra={token}
        explain={(error) => {
          if (error.code === "link_invalid") setState("expired");
          if (error.code === "not_signed_in") {
            return "Sign in with your old address first. Then open the link from the email again, in this browser.";
          }
        }}
        onDone={() => {
          forgetLinkToken();
          setState("done");
        }}
      >
        <SubmitButton working="Changing...">Use this address</SubmitButton>
        <Button asChild>
          <Link href="/">Cancel</Link>
        </Button>
      </Form>
    </SignedOut>
  );
}

export function StopChangeFlow({ site }) {
  const [state, setState] = useLinkState();
  if (state === "done") {
    return (
      <Result
        site={site}
        title="The change is stopped"
        text="Your account keeps its address. If you did not ask for the change, someone else knows your password. Choose a new one now."
        href="/forgot-password"
        button="Choose a new password"
      />
    );
  }
  if (state === "expired") {
    return (
      <SignedOut site={site} stop={1}>
        <Expired
          href="/forgot-password"
          text="The change was already stopped or finished, or the link is too old. If you did not ask for a change, choose a new password now."
        >
          Choose a new password
        </Expired>
      </SignedOut>
    );
  }
  return (
    <SignedOut site={site} stop={7}>
      <Title text="Someone who is signed in to your account asked to use another address for it.">
        Stop the email change?
      </Title>
      <Form
        path="/auth/email/change/stop"
        extra={token}
        tooMany="tries from your network"
        explain={(error) => {
          if (error.code === "link_invalid") setState("expired");
        }}
        onDone={() => {
          forgetLinkToken();
          setState("done");
        }}
      >
        <SubmitButton working="Stopping...">Stop the change</SubmitButton>
      </Form>
      <p className="text-muted">Was it you? Close this page and nothing happens.</p>
    </SignedOut>
  );
}
