import "server-only";

import { redirect } from "next/navigation";

import { Down } from "@/components/auth/down";
import { readSession, readSite } from "@/lib/api-server";

/**
 * Loads what every signed-out page needs, then shows `render({ site, session })`.
 * `guestsOnly` sends people who are signed in to `next`. That is also the last step of a sign-in with a provider.
 */
export async function signedOutPage(render, { guestsOnly = false, next = "/" } = {}) {
  const [{ site, down, requestId }, session] = await Promise.all([readSite(), readSession()]);
  if (down) return <Down requestId={requestId} />;
  if (!site.set_up) redirect("/setup");
  if (guestsOnly && session.state === "in") redirect(next);
  return render({ site, session });
}
