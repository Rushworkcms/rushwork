"use client";

import { ActionButton } from "@/components/ui/action-button";
import { send } from "@/lib/api-client";
import { askDevice, deviceProblem, goToProvider, PROVIDERS } from "@/lib/ways-in";
import { generalProblem } from "@/lib/problems";

const TRIES = "sign-ins from your network";

/** Signing in without typing a password. */
export function OtherWays({ site, next, onDone }) {
  // The token of an invitation stands after the # sign and would be lost on the way to another site.
  const providers = next === "/invitation" ? [] : site.providers;
  if (!site.passkeys && !providers.length) return null;

  async function withPasskey() {
    const { credential, error } = await askDevice("get", "/auth/passkeys/sign-in/start");
    if (error) return deviceProblem(error, TRIES);
    const answer = await send("POST", "/auth/passkeys/sign-in", { credential });
    if (answer.error) return deviceProblem(answer.error, TRIES);
    onDone();
  }

  return (
    <div role="group" aria-label="Other ways to sign in" className="flex flex-col gap-3 border-t pt-7">
      {site.passkeys && (
        <ActionButton run={withPasskey} working="Waiting for your device...">
          Sign in with a passkey
        </ActionButton>
      )}
      {providers.map((provider) => (
        <ActionButton
          key={provider}
          working={`Opening ${PROVIDERS[provider]}...`}
          run={async () => {
            const error = await goToProvider(`/auth/providers/${provider}/start`, { next });
            return error && generalProblem(error, TRIES).text;
          }}
        >
          Continue with {PROVIDERS[provider]}
        </ActionButton>
      ))}
    </div>
  );
}
