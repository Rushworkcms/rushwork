"use client";

import { useRef } from "react";
import Link from "next/link";

import { News, PageHeader, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { ConnectedAccounts, Passkeys } from "@/components/studio/ways-in";
import { Button } from "@/components/ui/button";
import { PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { send } from "@/lib/api-client";
import { confirmPath } from "@/lib/confirm";
import { generalProblem } from "@/lib/problems";
import { useQuestions } from "@/lib/questions";

export function Security({ arrived, changed, added, security, paths, open }) {
  const questions = useQuestions(open, arrived);
  const { asking: part, news, setNews, ask, close, router } = questions;

  /** Opens a part of this page, or asks for the password and code first. */
  function start(name, event) {
    if (paths[name] === confirmPath(name)) return router.push(paths[name]);
    ask(name, event);
  }

  function finish(text) {
    close();
    setNews(text);
    router.refresh();
  }

  return (
    <>
      <News news={news} />
      <PageHeader title="Security" description="How your account is protected." />
      <SettingsGroup title="Password" description="For signing in with your email address.">
        {part === "password" ? (
          <ChangePassword
            onCancel={close}
            onDone={() =>
              finish("Your password is changed. Your other devices are signed out, and we sent you an email about it.")
            }
          />
        ) : (
          <SettingsItem name="Your password" text={changed}>
            <Button onClick={(event) => start("password", event)}>Change password</Button>
          </SettingsItem>
        )}
      </SettingsGroup>
      <TwoStep
        added={added}
        twoStep={security.two_step}
        paths={paths}
        asking={part === "off"}
        onAsk={(event) => start("off", event)}
        onKeep={close}
        onOff={() =>
          finish("Two-step codes are off. Your other devices are signed out, and we sent you an email about it.")
        }
      />
      <Passkeys
        security={security}
        questions={questions}
        onAdd={(event) => start("passkey", event)}
        onAdded={() => finish("Your passkey is added. We sent you an email about it.")}
      />
      <ConnectedAccounts security={security} questions={questions} />
      <SettingsGroup title="Where you are signed in" description="Check this when something looks odd.">
        <SettingsItem
          name={security.devices === 1 ? "1 device" : `${security.devices} devices`}
          text={security.devices === 1 ? "Only the one you use now." : "The one you use now is included."}
        >
          <Button asChild>
            <Link href="/account/devices">See devices</Link>
          </Button>
        </SettingsItem>
        <SettingsItem
          name="Security activity"
          text={
            security.refused_at ? (
              <>
                Last refused sign-in: <When at={security.refused_at} />.
              </>
            ) : (
              "No sign-in was refused."
            )
          }
        >
          <Button asChild>
            <Link href="/account/activity">See activity</Link>
          </Button>
        </SettingsItem>
      </SettingsGroup>
    </>
  );
}

function ChangePassword({ onCancel, onDone }) {
  return (
    <div className="flex max-w-[480px] flex-col gap-5">
      <div>
        <h3 className="font-medium">Change your password</h3>
        <p className="text-muted">Your other devices are signed out. This one stays signed in.</p>
      </div>
      <Form
        path="/auth/password/change"
        explain={(error) => {
          if (error.code === "step_up_required") window.location.replace(confirmPath("password"));
          return error.code === "sign_in_failed" && "Your current password is not right.";
        }}
        onDone={onDone}
      >
        <FormField as={PasswordField} label="Current password" name="current_password" autoFocus />
        <FormField as={PasswordField} label="New password" name="new_password" isNew />
        <div className="flex flex-wrap gap-3">
          <SubmitButton working="Changing...">Change password</SubmitButton>
          <Button onClick={onCancel}>Cancel</Button>
        </div>
      </Form>
    </div>
  );
}

function TwoStep({ added, twoStep, paths, asking, onAsk, onKeep, onOff }) {
  const button = useRef(null);
  const left = twoStep.recovery_codes_left;

  async function turnOff() {
    const { error } = await send("POST", "/auth/mfa/disable");
    if (error?.code === "step_up_required") return window.location.replace(confirmPath("off"));
    // Turned off from another device in the meantime.
    if (error && error.code !== "not_found") {
      return error.code === "required_by_role"
        ? "Your account needs two-step codes now, so they stay on."
        : generalProblem(error).text;
    }
    onOff();
  }

  if (!added) {
    return (
      <SettingsGroup title="Two-step codes" description="A code from your phone, asked after your password.">
        <SettingsItem name="Status" text="With them on, somebody who learns your password still cannot sign in.">
          <div className="flex flex-wrap items-center gap-4">
            <Status tone="muted">Off</Status>
            <Button asChild>
              <Link href={paths.app}>Turn on</Link>
            </Button>
          </div>
        </SettingsItem>
      </SettingsGroup>
    );
  }
  return (
    <SettingsGroup title="Two-step codes" description="A code from your phone, asked after your password.">
      {asking ? (
        <Question
          title="Turn off two-step codes?"
          text="Your password alone then opens your account. Your recovery codes stop working, and your other devices are signed out."
          yes="Turn off"
          working="Turning off..."
          onYes={turnOff}
          onNo={() => {
            onKeep();
            // The button is back only after this change is drawn.
            requestAnimationFrame(() => button.current?.focus());
          }}
        />
      ) : (
        <SettingsItem
          name="Status"
          text={
            twoStep.required
              ? "The owner of an installation needs them, so they cannot be turned off."
              : "You can turn them off. We advise against it."
          }
        >
          <div className="flex flex-wrap items-center gap-4">
            <Status tone="success">On</Status>
            {!twoStep.required && (
              <Button ref={button} variant="danger" onClick={onAsk}>
                Turn off
              </Button>
            )}
          </div>
        </SettingsItem>
      )}
      <SettingsItem name="Authenticator app" text={`${added} Replacing it stops the old one.`}>
        <Button asChild>
          <Link href={paths.app}>Replace the app</Link>
        </Button>
      </SettingsItem>
      <SettingsItem
        name="Recovery codes"
        text={
          left
            ? `${left} of 10 left. Each one works once.`
            : "None left. Without them, a lost phone locks you out of your account."
        }
      >
        <Button asChild>
          <Link href={paths.codes}>Make new codes</Link>
        </Button>
      </SettingsItem>
    </SettingsGroup>
  );
}
