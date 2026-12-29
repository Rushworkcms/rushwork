import { redirect } from "next/navigation";

import { Authenticator } from "@/components/studio/authenticator";
import { readSecurity } from "@/lib/api-server";
import { confirmPath } from "@/lib/confirm";

export const metadata = { title: "Authenticator app" };

export default async function AuthenticatorPage() {
  const security = await readSecurity();
  if (!security.checked) redirect(confirmPath("app"));
  return <Authenticator replacing={Boolean(security.two_step.added_at)} />;
}
