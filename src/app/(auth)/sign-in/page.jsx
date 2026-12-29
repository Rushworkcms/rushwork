import { SignInFlow } from "@/components/auth/sign-in-flow";
import { safePath } from "@/lib/safe-path";
import { signedOutPage } from "@/lib/signed-out-page";
import { tripProblem } from "@/lib/ways-in";

export const metadata = { title: "Sign in" };

export default async function SignInPage({ searchParams }) {
  const { ended, step, problem, provider, ...params } = await searchParams;
  const next = safePath(params.next);
  return signedOutPage(
    ({ site, session }) => (
      <SignInFlow
        site={site}
        ended={ended !== undefined && session.state === "ended"}
        next={next}
        codeFirst={step === "code"}
        problem={tripProblem(problem, provider)}
      />
    ),
    { guestsOnly: true, next },
  );
}
