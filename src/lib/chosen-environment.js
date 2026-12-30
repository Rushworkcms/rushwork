import "server-only";

import { cookies } from "next/headers";

import { readProject } from "@/lib/api-server";
import { ENVIRONMENT_COOKIE, PLACES } from "@/lib/environments";

/** What the person chose in the header for this project. Without a choice, or when that one does not exist, production. */
export async function chosenEnvironment(slug) {
  const kind = (await cookies()).get(ENVIRONMENT_COOKIE)?.value;
  if (!Object.hasOwn(PLACES, kind ?? "")) return "production";
  if (kind !== "staging") return kind;
  // The only one that can be missing.
  const { data } = await readProject(slug);
  return data?.environments.some((environment) => environment.kind === kind) ? kind : "production";
}
