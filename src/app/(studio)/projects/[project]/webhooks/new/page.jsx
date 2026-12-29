import { redirect } from "next/navigation";

import { NewWebhook } from "@/components/project/webhook-form";
import { readSecurity } from "@/lib/api-server";
import { confirmAt } from "@/lib/confirm";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Add a webhook" };

export default function NewWebhookPage({ params }) {
  return projectPage(params, "webhooks", { list: "/environments" }, async ({ project, base, list }) => {
    if (!project.permissions.includes("webhooks.manage"))
      return <Refused reason="permission_denied" part="this page" />;
    // Asked before the form, so nothing typed is lost.
    if (!(await readSecurity()).checked) redirect(confirmAt(`${base}/webhooks/new`));
    return <NewWebhook base={base} {...list} />;
  });
}
