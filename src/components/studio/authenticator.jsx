"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { NewAppSecret, useNewApp } from "@/components/auth/new-app";
import { BackLink, PageHeader, SettingsGroup } from "@/components/layout/page";
import { ShowCodes } from "@/components/studio/show-codes";
import { Button } from "@/components/ui/button";
import { CodeField, sixDigits, WRONG_CODE } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Note } from "@/components/ui/note";
import { confirmPath } from "@/lib/confirm";
import { generalProblem } from "@/lib/problems";

export function Authenticator({ replacing }) {
  const router = useRouter();
  const { app, problem, again } = useNewApp();
  const [over, setOver] = useState(false);
  const [codes, setCodes] = useState(null);

  // The page was open for longer than the check counts, or the session is gone.
  const leave = problem?.code === "step_up_required" || problem?.code === "not_signed_in";
  useEffect(() => {
    if (leave) window.location.replace(confirmPath("app"));
  }, [leave]);

  if (codes) return <ShowCodes codes={codes} />;

  const trouble = over
    ? "Five wrong codes, or half an hour is over. Start again with a new QR code."
    : problem && !leave && generalProblem(problem).text;
  return (
    <>
      <BackLink href="/account/security">All security settings</BackLink>
      <PageHeader
        title={replacing ? "Replace your authenticator app" : "Turn on two-step codes"}
        description={
          replacing
            ? "The old app keeps working until you finish. Then your other devices are signed out."
            : "Signing in then needs your password and a code from an app on your phone. Your other devices are signed out."
        }
      />
      {trouble ? (
        <SettingsGroup
          title="1. Add Rushwork"
          description="Scan this with any authenticator app, or copy the key into it."
        >
          <div className="flex flex-col items-start gap-5">
            <Note role="alert" tone="danger">
              {trouble}
            </Note>
            <Button
              variant="primary"
              onClick={() => {
                setOver(false);
                again();
              }}
            >
              {over ? "Get a new QR code" : "Try again"}
            </Button>
          </div>
        </SettingsGroup>
      ) : (
        <>
          <SettingsGroup
            title="1. Add Rushwork"
            description="Scan this with any authenticator app, or copy the key into it."
          >
            <NewAppSecret app={app} />
          </SettingsGroup>
          <SettingsGroup title="2. Type the code" description="The 6 digits the app shows now.">
            <div className="max-w-[480px]">
              <Form
                path="/auth/mfa/totp/confirm"
                check={sixDigits}
                explain={(error) => {
                  if (error.code === "attempt_over") setOver(true);
                  if (error.code === "code_invalid") return WRONG_CODE;
                }}
                onDone={(data) => {
                  setCodes(data.recovery_codes);
                  router.refresh();
                }}
              >
                <FormField as={CodeField} name="code" />
                <div className="flex flex-wrap gap-3">
                  <SubmitButton working={replacing ? "Replacing..." : "Turning on..."}>
                    {replacing ? "Use this app" : "Turn on two-step codes"}
                  </SubmitButton>
                  <Button asChild>
                    <Link href="/account/security">{replacing ? "Keep the old app" : "Cancel"}</Link>
                  </Button>
                </div>
              </Form>
            </div>
          </SettingsGroup>
        </>
      )}
    </>
  );
}
