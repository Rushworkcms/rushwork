import { redirect } from "next/navigation";

import { ProtectFlow } from "@/components/auth/protect-flow";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Protect this account" };

export default function ProtectAccountPage() {
  return signedOutPage(({ site, session }) => {
    if (session.state !== "in") redirect("/sign-in");
    if (!session.person.two_step_missing) redirect("/");
    return <ProtectFlow site={site} />;
  });
}
