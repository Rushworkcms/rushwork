import { redirect } from "next/navigation";

import { Confirm } from "@/components/studio/confirm";
import { readSecurity } from "@/lib/api-server";
import { backFrom, confirmPath, mayReturnTo, PURPOSES, sensitivePath } from "@/lib/confirm";

export const metadata = { title: "Confirm that it is you" };

export default async function ConfirmPage({ searchParams }) {
  const { for: purpose, at } = await searchParams;
  const security = await readSecurity();
  const ways = {
    withCode: Boolean(security.two_step.added_at),
    withPasskey: security.passkeys_possible && security.passkeys.length > 0,
  };

  if (typeof at === "string" && mayReturnTo(at)) {
    if (security.checked) redirect(at);
    const back = backFrom(at);
    return <Confirm to={at} back={back === "/account/security" ? undefined : back} {...ways} />;
  }
  if (!Object.hasOwn(PURPOSES, purpose ?? "")) redirect("/account/security");
  const path = sensitivePath(purpose, security);
  if (path !== confirmPath(purpose)) redirect(path);
  return <Confirm to={PURPOSES[purpose].to} {...ways} />;
}
