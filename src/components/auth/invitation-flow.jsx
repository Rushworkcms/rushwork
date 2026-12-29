"use client";

import { useEffect, useState } from "react";
import Link from "next/link";

import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";
import { DotLoader } from "@/components/ui/dot-loader";
import { Field, PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { LinkButton } from "@/components/ui/link-button";
import { Note } from "@/components/ui/note";
import { Question } from "@/components/ui/question";
import { send } from "@/lib/api-client";
import { linkToken } from "@/lib/link-token";
import { generalProblem } from "@/lib/problems";

const token = () => ({ token: linkToken() });

/** A newer link pasted into the same tab changes only the part after the # sign. The key starts the page over. */
export function InvitationFlow({ site }) {
  const [link, setLink] = useState(0);
  useEffect(() => {
    const another = () => setLink((link) => link + 1);
    window.addEventListener("hashchange", another);
    return () => window.removeEventListener("hashchange", another);
  }, []);
  return <Invitation key={link} site={site} />;
}

/**
 * Opening the link changes nothing, so a mail scanner cannot use it up. The person first sees who invites them.
 * The server compares the address again when they join.
 */
function Invitation({ site }) {
  const [state, setState] = useState("form");
  const [details, setDetails] = useState(null);
  const [problem, setProblem] = useState(null);
  const [leaving, setLeaving] = useState(false);

  useEffect(() => {
    let stale = false;
    send("POST", "/invitations/inspect", token()).then(({ data, error }) => {
      if (stale) return;
      if (error?.code === "link_invalid") return setState("expired");
      if (error) return setProblem(generalProblem(error, "links from your network"));
      setDetails(data);
    });
    return () => {
      stale = true;
    };
  }, []);

  if (state === "expired") {
    return (
      <SignedOut site={site} stop={1}>
        <Title
          arrived
          text="It was already used, cancelled or is older than 7 days. Ask the person who invited you for a new one."
        >
          This invitation no longer works
        </Title>
        <Button asChild>
          <Link href="/">Go to the start page</Link>
        </Button>
      </SignedOut>
    );
  }
  if (state === "declined") {
    return (
      <SignedOut site={site} stop={1}>
        <Title arrived text="You can close this page. If you change your mind, ask for a new invitation.">
          You declined the invitation
        </Title>
      </SignedOut>
    );
  }
  if (!details) {
    return (
      <SignedOut site={site} stop={3}>
        <Title text={problem ? "Nothing has happened to your invitation." : "One moment."}>Your invitation</Title>
        {problem ? (
          <>
            <Note role="alert" tone={problem.wait ? "wait" : "danger"}>
              {problem.text}
            </Note>
            <Button variant="primary" onClick={() => window.location.reload()}>
              Try again
            </Button>
          </>
        ) : (
          <p role="status" className="flex items-center gap-2.5 text-muted">
            <DotLoader />
            Reading the invitation...
          </p>
        )}
      </SignedOut>
    );
  }

  const { project, role, invited_by, address, visitor, needs_two_step } = details;
  const enter = ({ project }) => {
    window.location.replace(`/projects/${project}`);
    return "leaving";
  };
  const explain = (error) => {
    if (error.code === "link_invalid") setState("expired");
    // The person signed in or out in another tab. Asking again shows the right step.
    if (["other_address", "not_signed_in"].includes(error.code)) window.location.reload();
  };

  if (visitor === "other_address") {
    return (
      <SignedOut site={site} stop={3}>
        <Title arrived text={`The invitation is for ${address}. You are signed in with a different address.`}>
          This invitation is for another address
        </Title>
        <div className="flex flex-wrap gap-3">
          <Button
            variant="primary"
            aria-disabled={leaving}
            onClick={async () => {
              if (leaving) return;
              setLeaving(true);
              const { error } = await send("POST", "/auth/logout");
              if (!error) return window.location.reload();
              setLeaving(false);
              setProblem(generalProblem(error));
            }}
          >
            {leaving && <DotLoader />}
            {leaving ? "Signing out..." : "Sign out and continue"}
          </Button>
          <Button asChild>
            <Link href="/">Stay signed in</Link>
          </Button>
        </div>
      </SignedOut>
    );
  }

  return (
    <SignedOut site={site} stop={visitor === "new_account" ? 5 : 7}>
      <Title arrived text={`${invited_by} invites you with the role ${role}. The invitation is for ${address}.`}>
        Join {project}
      </Title>
      <ul className="flex list-disc flex-col gap-1 pl-5 text-muted marker:text-control">
        <li>People in the project see your name and your email address.</li>
        {needs_two_step && (
          <li>This role needs two-step codes. You set them up with an app on your phone after joining.</li>
        )}
      </ul>
      {state === "declining" ? (
        <Question
          title="Decline this invitation?"
          text="The link stops working."
          yes="Decline"
          working="Declining..."
          onNo={() => setState("form")}
          onYes={async () => {
            const { error } = await send("POST", "/invitations/decline", token());
            if (error?.code === "link_invalid") return void setState("expired");
            if (error) return generalProblem(error).text;
            setState("declined");
          }}
        />
      ) : (
        <>
          {visitor === "sign_in" ? (
            <Button asChild variant="primary">
              {/* The token stays after the # sign and comes back with the person. */}
              <a href={`/sign-in?next=/invitation#${linkToken()}`}>Sign in to join</a>
            </Button>
          ) : (
            <Form path="/invitations/accept" extra={token} tooMany="tries" explain={explain} onDone={enter}>
              {visitor === "new_account" && (
                <>
                  <FormField as={Field} label="Name" name="name" autoComplete="name" />
                  <FormField as={PasswordField} label="Password" name="password" isNew />
                </>
              )}
              <SubmitButton working="Joining...">
                {visitor === "new_account" ? "Create account and join" : "Join project"}
              </SubmitButton>
            </Form>
          )}
          <p>
            <LinkButton onClick={() => setState("declining")}>Decline the invitation</LinkButton>
          </p>
        </>
      )}
    </SignedOut>
  );
}
