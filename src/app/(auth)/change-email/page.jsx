import { ChangeEmailFlow } from "@/components/auth/email-flows";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Use new email" };

export default function ChangeEmailPage() {
  return signedOutPage(({ site }) => <ChangeEmailFlow site={site} />);
}
