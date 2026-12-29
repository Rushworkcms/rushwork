"use client";

import { SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { When } from "@/components/ui/when";
import { send } from "@/lib/api-client";
import { confirmAt, confirmPath } from "@/lib/confirm";
import { generalProblem, thingName } from "@/lib/problems";
import { askDevice, deviceProblem, goToProvider, PROVIDERS } from "@/lib/ways-in";

const placeOf = (question) => `/account/security?ask=${question}`;

const Used = ({ verb, item }) => (
  <>
    {verb} <When inside at={item.added_at} />.{" "}
    {item.last_used_at ? (
      <>
        Last used <When inside at={item.last_used_at} />.
      </>
    ) : (
      "Not used yet."
    )}
  </>
);

/** The questions of the page, for a change that needs a fresh check first. */
function useChange(security, { asking, ask, close, act, router }) {
  return {
    asking,
    close,
    act,
    open: (question) => (event) =>
      security.checked ? ask(question, event) : router.push(confirmAt(placeOf(question))),
  };
}

export function Passkeys({ security, questions, onAdd, onAdded }) {
  const { asking, close, act, open } = useChange(security, questions);
  if (!security.passkeys_possible) return null;

  async function add({ name }) {
    const { credential, error } = await askDevice("create", "/account/passkeys/start");
    return error ? { error } : send("POST", "/account/passkeys", { name, credential });
  }

  return (
    <SettingsGroup
      title="Passkeys"
      description="Sign in with the fingerprint, face or PIN of your device. No password or code is asked."
    >
      {security.passkeys.map((passkey) => {
        const question = `remove-${passkey.id}`;
        return asking === question ? (
          <Question
            key={passkey.id}
            title={`Remove ${passkey.name}?`}
            text="It no longer opens your account. Delete it on the device too, so that it is not offered there."
            yes="Remove passkey"
            working="Removing..."
            onNo={close}
            onYes={() =>
              act("DELETE", `/account/passkeys/${passkey.id}`, {
                at: placeOf(question),
                done: () => `${passkey.name} is removed. We sent you an email about it.`,
              })
            }
          />
        ) : (
          <SettingsItem key={passkey.id} name={passkey.name} text={<Used verb="Added" item={passkey} />}>
            <Button variant="danger" aria-label={`Remove ${passkey.name}`} onClick={open(question)}>
              Remove
            </Button>
          </SettingsItem>
        );
      })}
      {asking === "passkey" ? (
        <div className="flex max-w-[480px] flex-col gap-5">
          <div>
            <h3 className="font-medium">Add a passkey</h3>
            <p className="text-muted">Your browser asks next where to keep it and how you confirm it.</p>
          </div>
          <Form
            request={add}
            words={thingName("passkey")}
            check={({ name }) => !name.trim() && { name: "name", text: "Type a name for the passkey." }}
            explain={(error) => {
              if (error.code === "step_up_required") window.location.replace(confirmPath("passkey"));
              if (error.code === "passkey_refused") return "The answer of your device could not be checked. Try again.";
              return !["too_many", "invalid_fields"].includes(error.code) && deviceProblem(error);
            }}
            onDone={onAdded}
          >
            <FormField
              as={Field}
              label="Name"
              name="name"
              hint="So that you know it again in this list, such as My laptop."
              autoFocus
            />
            <div className="flex flex-wrap gap-3">
              <SubmitButton working="Waiting for your device...">Add passkey</SubmitButton>
              <Button onClick={close}>Cancel</Button>
            </div>
          </Form>
        </div>
      ) : (
        <SettingsItem
          name={security.passkeys.length ? "Another device" : "No passkeys yet"}
          text={
            security.passkeys.length
              ? "A second passkey helps when you lose the first device."
              : "A passkey works only on the real address of this site, so a copy of this page cannot steal it."
          }
        >
          <Button onClick={onAdd}>Add a passkey</Button>
        </SettingsItem>
      )}
    </SettingsGroup>
  );
}

export function ConnectedAccounts({ security, questions }) {
  const { asking, close, act, open } = useChange(security, questions);
  const connected = security.connected_accounts;
  const missing = security.providers.filter((provider) => !connected.some((one) => one.provider === provider));
  if (!connected.length && !missing.length) return null;
  return (
    <SettingsGroup
      title="Connected accounts"
      description="Each one opens your account in place of the password. Two-step codes are still asked."
    >
      {connected.map((account) => {
        const name = PROVIDERS[account.provider];
        const question = `disconnect-${account.id}`;
        return asking === question ? (
          <Question
            key={account.id}
            title={`Disconnect ${name}?`}
            text={`${account.label} no longer opens your account here. Your password still does.`}
            yes={`Disconnect ${name}`}
            working="Disconnecting..."
            onNo={close}
            onYes={() =>
              act("DELETE", `/account/connected-accounts/${account.id}`, {
                at: placeOf(question),
                done: () => `${name} is disconnected. We sent you an email about it.`,
              })
            }
          />
        ) : (
          <SettingsItem
            key={account.id}
            name={name}
            text={
              <>
                <span className="wrap-anywhere">{account.label}</span>. <Used verb="Connected" item={account} />
              </>
            }
          >
            <Button variant="danger" aria-label={`Disconnect ${name}`} onClick={open(question)}>
              Disconnect
            </Button>
          </SettingsItem>
        );
      })}
      {missing.map((provider) => {
        const name = PROVIDERS[provider];
        const question = `connect-${provider}`;
        return asking === question ? (
          <Question
            key={provider}
            tone="primary"
            title={`Connect your ${name} account?`}
            text={`${name} asks who you are and sends you back here. Rushwork cannot read or change anything there.`}
            yes={`Go to ${name}`}
            working={`Opening ${name}...`}
            onNo={close}
            onYes={async () => {
              const error = await goToProvider(`/account/connected-accounts/${provider}/start`);
              if (error?.code === "step_up_required") return window.location.assign(confirmAt(placeOf(question)));
              return error && generalProblem(error).text;
            }}
          />
        ) : (
          <SettingsItem key={provider} name={name} text="Not connected.">
            <Button aria-label={`Connect ${name}`} onClick={open(question)}>
              Connect
            </Button>
          </SettingsItem>
        );
      })}
    </SettingsGroup>
  );
}
