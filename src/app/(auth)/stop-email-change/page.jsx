import { StopChangeFlow } from "@/components/auth/email-flows";
import { signedOutPage } from "@/lib/signed-out-page";

export const metadata = { title: "Stop email change" };

export default function StopEmailChangePage() {
  return signedOutPage(({ site }) => <StopChangeFlow site={site} />);
}
