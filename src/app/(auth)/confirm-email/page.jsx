import { ConfirmFlow } from "@/components/auth/email-flows";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Confirm email" };

export default function ConfirmEmailPage() {
  return signedOutPage(({ site, session }) => <ConfirmFlow site={site} signedIn={session.state === "in"} />);
}
