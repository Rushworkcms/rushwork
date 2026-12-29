import { Security } from "@/components/studio/security";
import { readAccount, readSecurity } from "@/lib/api-server";
import { confirmPath, PURPOSES, sensitivePath } from "@/lib/confirm";
import { daysAgo } from "@/lib/dates";
import { tripDone, tripProblem } from "@/lib/ways-in";

export const metadata = { title: "Security" };

export default async function SecurityPage({ searchParams }) {
  const [account, security, { open, ask, connected, problem, provider }] = await Promise.all([
    readAccount(),
    readSecurity(),
    searchParams,
  ]);
  const { added_at: added } = security.two_step;
  const paths = Object.fromEntries(Object.keys(PURPOSES).map((name) => [name, sensitivePath(name, security)]));
  // An address with "open" may be old. The part opens only while the last check still counts.
  const mayOpen = Object.hasOwn(PURPOSES, open ?? "") && paths[open] !== confirmPath(open);
  // The questions of single rows. One that fits no row opens nothing.
  const question = security.checked && typeof ask === "string" ? ask : undefined;
  const failed = tripProblem(problem, provider);
  return (
    <Security
      arrived={failed ? { tone: "danger", text: failed } : tripDone(connected)}
      changed={`Changed ${daysAgo(account.password_changed_at)}.`}
      added={added && `Added ${daysAgo(added)}.`}
      security={security}
      paths={paths}
      open={mayOpen ? open : question}
    />
  );
}
