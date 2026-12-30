import "server-only";

import { cache } from "react";
import { cookies, headers } from "next/headers";
import { notFound, redirect } from "next/navigation";

const API = process.env.RUSHWORK_API_URL ?? "http://127.0.0.1:8000";
const SESSION = "__Host-cms_session";

/** Reading sends only words from the address of the page. When the server does not know one, that page does not exist. */
const WRONG_ADDRESS = [400, 404, 422];

/** `status` 0 means that nothing useful answered. */
async function read(path, sent) {
  try {
    const response = await fetch(API + path, { headers: sent, cache: "no-store", signal: AbortSignal.timeout(4000) });
    return { status: response.status, body: await response.json() };
  } catch {
    return { status: 0, body: {} };
  }
}

/**
 * Reads something for the person whose browser asked. The server decides whether they may see it.
 * It also gets the browser and the address, so a refused try names the right device.
 * The server believes the address only from a proxy in its settings.
 */
export async function readAs(path) {
  const session = (await cookies()).get(SESSION);
  const asked = await headers();
  const passed = ["user-agent", "x-forwarded-for"].flatMap((name) =>
    asked.has(name) ? [[name, asked.get(name)]] : [],
  );
  return read(path, { ...Object.fromEntries(passed), ...(session && { cookie: `${SESSION}=${session.value}` }) });
}

/** For pages behind the sign-in. The layout has already handled every other answer. */
async function readMine(path) {
  const { status, body } = await readAs(`/api/v1${path}`);
  if (status === 401 || body.error?.code === "two_step_required") redirect("/");
  if (WRONG_ADDRESS.includes(status)) notFound();
  if (status !== 200) throw new Error("The account could not be read");
  return body;
}

/**
 * Reads something of one project. Returns `{ data }`, or `{ refused }` with the reason, which a page shows in words.
 * A project that is gone and one of other people look the same.
 */
export const readProject = cache(async (project, path = "") => {
  const { status, body } = await readAs(`/api/v1/projects/${encodeURIComponent(project)}${path}`);
  if (status === 200) return { data: body };
  if (status === 401) redirect("/");
  if (WRONG_ADDRESS.includes(status)) return { refused: "not_found" };
  if (["permission_denied", "project_suspended", "two_step_required"].includes(body.error?.code)) {
    return { refused: body.error.code };
  }
  throw new Error("The project could not be read");
});

/** `filters` are the names that the server knows. Empty ones are left out. */
export function readProjects(filters) {
  const query = new URLSearchParams(Object.entries(filters).filter(([, value]) => value));
  return readMine(`/projects${query.size ? `?${query}` : ""}`);
}

/** Only what the picker shows: address, name and state. */
export const readProjectNames = () => readMine("/projects/names");

/** Only for the person who runs the server. For everyone else the page does not exist. */
async function readAsServerOwner(path) {
  const { status, body } = await readAs(`/api/v1/installation/projects${path}`);
  if (status === 401) redirect("/");
  if (WRONG_ADDRESS.includes(status)) notFound();
  if (status !== 200) throw new Error("The projects could not be read");
  return body;
}

export const readServerProjects = (after) => readAsServerOwner(after ? `?after=${encodeURIComponent(after)}` : "");
export const readServerLimits = (project) => readAsServerOwner(`/${encodeURIComponent(project)}/limits`);

export const readAccount = () => readMine("/account/profile");
export const readSecurity = () => readMine("/account/security");
export const readDevices = () => readMine("/auth/sessions");
/** `before` is the ID of the last event on the page before. */
export const readActivity = (before) =>
  readMine(`/account/activity${before ? `?before=${encodeURIComponent(before)}` : ""}`);

export const readSession = cache(async () => {
  const hadCookie = (await cookies()).has(SESSION);
  if (!hadCookie) return { state: "out" };
  const { status, body } = await readAs("/api/v1/auth/session");
  if (status === 200) return { state: "in", person: body };
  if (status === 401) return { state: "ended" };
  return { state: "down", requestId: body.error?.request_id };
});

/** The name, the sentence and the layout of the signed-out pages. */
export const readSite = cache(async () => {
  const { status, body } = await read("/api/v1/installation/sign-in-page");
  return status === 200 ? { site: body } : { down: true, requestId: body.error?.request_id };
});

/** Each value is "up", "down", "off" or "unknown". */
export async function readHealth() {
  const { status, body } = await read("/health/ready");
  if (status === 200) return { api: "up", database: "up", redis: body.redis };
  if (body.error?.code === "unavailable") return { api: "up", database: "down", redis: "unknown" };
  return { api: "down", database: "unknown", redis: "unknown" };
}
