import { redirect } from "next/navigation";

import { NewKey } from "@/components/project/new-key";
import { readSecurity } from "@/lib/api-server";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { confirmAt } from "@/lib/confirm";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Create an API key" };

export default function NewKeyPage({ params }) {
  return projectPage(params, "API keys", { usage: "/usage" }, async ({ project, base, usage }) => {
    if (!project.permissions.includes("keys.manage")) return <Refused reason="permission_denied" part="this page" />;
    // Asked before the form, so nothing typed is lost.
    if (!(await readSecurity()).checked) redirect(confirmAt(`${base}/keys/new`));
    const chosen = await chosenEnvironment(project.slug);
    return <NewKey project={project} base={base} chosen={chosen} most={usage.requests.most} />;
  });
}
