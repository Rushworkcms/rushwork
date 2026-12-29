import { redirect } from "next/navigation";

import { NewCodes } from "@/components/studio/new-codes";
import { readSecurity } from "@/lib/api-server";
import { confirmPath } from "@/lib/confirm";

export const metadata = { title: "Recovery codes" };

export default async function RecoveryCodesPage() {
  const security = await readSecurity();
  if (!security.two_step.added_at) redirect("/account/security");
  if (!security.checked) redirect(confirmPath("codes"));
  return <NewCodes left={security.two_step.recovery_codes_left} />;
}
