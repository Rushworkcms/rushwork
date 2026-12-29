import { InvitationFlow } from "@/components/auth/invitation-flow";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Your invitation" };

export default function InvitationPage() {
  return signedOutPage(({ site }) => <InvitationFlow site={site} />);
}
