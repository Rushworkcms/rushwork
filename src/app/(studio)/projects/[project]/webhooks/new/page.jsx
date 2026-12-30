import { redirect } from "next/navigation";

import { NewWebhook } from "@/components/project/webhook-form";
import { readSecurity } from "@/lib/api-server";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { confirmAt } from "@/lib/confirm";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Add a webhook" };

export default function NewWebhookPage({ params }) {
  return projectPage(params, "webhooks", {}, async ({ project, base }) => {
    if (!project.permissions.includes("webhooks.manage"))
      return <Refused reason="permission_denied" part="this page" />;
    // Asked before the form, so nothing typed is lost.
    if (!(await readSecurity()).checked) redirect(confirmAt(`${base}/webhooks/new`));
    return (
      <NewWebhook base={base} environments={project.environments} chosen={await chosenEnvironment(project.slug)} />
    );
  });
}
