import { RegisterFlow } from "@/components/auth/register-flow";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Create account" };

export default function RegisterPage() {
  return signedOutPage(({ site }) => <RegisterFlow site={site} />, { guestsOnly: true });
}
