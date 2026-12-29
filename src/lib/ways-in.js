import { send } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

export const PROVIDERS = { google: "Google", microsoft: "Microsoft", github: "GitHub" };

/**
 * Asks the server for a question and the device for its answer. Returns `{ credential }` or `{ error }`.
 * `kind` is "get" to use a passkey and "create" to make one.
 */
export async function askDevice(kind, path) {
  const browser = window.PublicKeyCredential;
  const read = kind === "get" ? "parseRequestOptionsFromJSON" : "parseCreationOptionsFromJSON";
  if (!browser?.[read]) return { error: { code: "device_unsupported" } };
  const { data, error } = await send("POST", path);
  if (error) return { error };
  try {
    const answer = await navigator.credentials[kind]({ publicKey: browser[read](data.options) });
    return { credential: answer.toJSON() };
  } catch (problem) {
    // Browsers say "not allowed" for a click on Cancel, for no matching passkey and for a wait that was too long.
    const code = { NotAllowedError: "device_stopped", InvalidStateError: "device_known" }[problem.name];
    return { error: { code: code ?? "device_unsupported" } };
  }
}

const DEVICE = {
  device_unsupported: "This browser cannot use passkeys here. Update it, or use another one.",
  device_stopped: "No passkey was used. You may have cancelled, or this device has none for Rushwork.",
  device_known: "This device already has a passkey for your account.",
  passkey_refused: "This passkey does not open an account here. It may have been removed. Use your password instead.",
  attempt_over: "That took longer than 5 minutes. Try again.",
};

export const deviceProblem = (error, tooMany) => DEVICE[error.code] ?? generalProblem(error, tooMany).text;

/** Opens the page of a provider. Returns the error, or nothing while the browser leaves. */
export async function goToProvider(path, body) {
  const { data, error } = await send("POST", path, body);
  if (error) return error;
  // The Back button can bring this page back exactly as it was, with a button that still waits.
  window.addEventListener("pageshow", ({ persisted }) => persisted && window.location.reload());
  window.location.assign(data.address);
}

const PROBLEMS = {
  over: (name) => `The way to ${name} and back took longer than 10 minutes, or it began in another browser. Try again.`,
  cancelled: (name) => `${name} did not confirm who you are. You may have cancelled there.`,
  refused: (name) => `The answer from ${name} could not be checked. Try again in a moment.`,
  not_connected: (name) =>
    `This ${name} account does not open an account here. Sign in with your password, then connect it under Security.`,
  taken: (name) => `This ${name} account is connected to an account already, or you have connected another one.`,
};

// Both functions read words from the address, where anyone can write "constructor".
const own = (list, key) => (typeof key === "string" && Object.hasOwn(list, key) ? list[key] : null);

/** The news after somebody comes back from a provider with a new connection, or null. */
export function tripDone(provider) {
  const name = own(PROVIDERS, provider);
  return name && `${name} is connected. We sent you an email about it.`;
}

/** The problem that somebody comes back with, or null. */
export function tripProblem(problem, provider) {
  const name = own(PROVIDERS, provider);
  const words = own(PROBLEMS, problem);
  return name && words && words(name);
}
