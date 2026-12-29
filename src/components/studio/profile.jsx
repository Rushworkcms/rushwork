"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";

import { PageHeader, Saved, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Field, PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Note } from "@/components/ui/note";
import { send } from "@/lib/api-client";
import { confirmPath } from "@/lib/confirm";
import { generalProblem } from "@/lib/problems";

export function Profile({ account, confirmFirst, open }) {
  const router = useRouter();
  const [changing, setChanging] = useState(open === "email" && !account.new_email);
  const [news, setNews] = useState(null);
  const [busy, setBusy] = useState(false);

  function tell(tone, text) {
    setNews({ tone, text });
    router.refresh();
  }

  async function resend() {
    if (busy) return;
    setBusy(true);
    const { error } = await send("POST", "/auth/email/resend-verification", { email: account.email });
    setBusy(false);
    if (error) return setNews({ tone: "danger", text: generalProblem(error, "emails").text });
    setNews({ tone: "success", text: `We sent a link to ${account.email}. Only the newest one works.` });
  }

  async function stop() {
    if (busy) return;
    setBusy(true);
    const { error } = await send("DELETE", "/auth/email/change");
    setBusy(false);
    if (error) return setNews({ tone: "danger", text: generalProblem(error).text });
    tell("success", "The change is stopped. Your email stays as it is.");
  }

  return (
    <>
      <Saved>{news && <Note tone={news.tone}>{news.text}</Note>}</Saved>
      <PageHeader title="Profile" description="What others see, and how we reach you." />
      <SettingsGroup title="You" description="People in your projects will see this beside your work.">
        <SettingsItem name="Name" text="Your full name or the name you work under.">
          <Form
            method="PATCH"
            path="/account/profile"
            onDone={() => tell("success", "Your name is saved.")}
            className="gap-3 md:w-[400px]"
          >
            <div className="flex items-start gap-2">
              <FormField
                as={Field}
                label="Name"
                hideLabel
                name="name"
                autoComplete="name"
                defaultValue={account.name}
              />
              <SubmitButton working="Saving...">Save name</SubmitButton>
            </div>
          </Form>
        </SettingsItem>
      </SettingsGroup>

      <SettingsGroup title="Email" description="For signing in and for messages about your account.">
        {changing ? (
          <div className="flex max-w-[480px] flex-col gap-5">
            <div>
              <h3 className="font-medium break-words">Change {account.email}</h3>
              <p className="text-muted">
                Nothing changes until you open the link we send to the new address. The old address gets a warning with
                a way to stop it.
              </p>
            </div>
            <Form
              path="/auth/email/change"
              explain={(error) => {
                if (error.code === "step_up_required") window.location.replace(confirmPath("email"));
                return error.code === "sign_in_failed" && "Your current password is not right.";
              }}
              onDone={() => {
                setChanging(false);
                tell("success", "We sent a link to your new address. Open it in this browser to finish.");
              }}
            >
              <FormField as={Field} label="New email" name="new_email" type="email" autoComplete="email" autoFocus />
              <FormField as={PasswordField} label="Current password" name="current_password" />
              <div className="flex flex-wrap gap-3">
                <SubmitButton working="Sending...">Send confirmation</SubmitButton>
                <Button onClick={() => setChanging(false)}>Cancel</Button>
              </div>
            </Form>
          </div>
        ) : (
          <SettingsItem
            name={account.email}
            text={
              account.new_email
                ? "Still the address you sign in with."
                : account.email_confirmed
                  ? "Confirmed. You sign in with it."
                  : "Not confirmed yet. Until you open the link we sent, you cannot reset a forgotten password."
            }
          >
            <div className="flex flex-wrap gap-2">
              {!account.email_confirmed && (
                <Button aria-disabled={busy} onClick={resend}>
                  Send the link again
                </Button>
              )}
              {!account.new_email && (
                <Button
                  onClick={() => {
                    if (confirmFirst) return router.push(confirmPath("email"));
                    setNews(null);
                    setChanging(true);
                  }}
                >
                  Change email
                </Button>
              )}
            </div>
          </SettingsItem>
        )}
        {account.new_email && !changing && (
          <SettingsItem name={account.new_email} text="Waiting. Open the link we sent there within 24 hours.">
            <Button aria-disabled={busy} onClick={stop}>
              Stop this change
            </Button>
          </SettingsItem>
        )}
      </SettingsGroup>
    </>
  );
}
