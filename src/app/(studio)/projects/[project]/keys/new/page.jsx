import { redirect } from "next/navigation";

import { NewKey } from "@/components/project/new-key";
import { readSecurity } from "@/lib/api-server";
import { confirmAt } from "@/lib/confirm";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Create an API key" };

export default function NewKeyPage({ params }) {
  return projectPage(params, "API keys", { list: "/environments" }, async ({ project, base, list }) => {
    if (!project.permissions.includes("keys.manage")) return <Refused reason="permission_denied" part="this page" />;
    // Asked before the form, so nothing typed is lost.
    if (!(await readSecurity()).checked) redirect(confirmAt(`${base}/keys/new`));
    return <NewKey base={base} {...list} />;
  });
}
