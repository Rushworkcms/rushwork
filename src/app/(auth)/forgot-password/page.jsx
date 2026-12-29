import { ForgotFlow } from "@/components/auth/password-flows";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Reset password" };

export default function ForgotPasswordPage() {
  return signedOutPage(({ site }) => <ForgotFlow site={site} />);
}
