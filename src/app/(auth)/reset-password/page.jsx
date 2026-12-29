import { ResetFlow } from "@/components/auth/password-flows";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Choose a new password" };

export default function ResetPasswordPage() {
  return signedOutPage(({ site }) => <ResetFlow site={site} />);
}
