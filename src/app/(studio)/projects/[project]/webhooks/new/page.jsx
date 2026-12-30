import { redirect } from "next/navigation";

import { NewWebhook } from "@/components/project/webhook-form";
import { readSecurity } from "@/lib/api-server";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { confirmAt } from "@/lib/confirm";
import { addingPage } from "@/lib/project-page";

export const metadata = { title: "Add a webhook" };

export default function NewWebhookPage({ params }) {
  return addingPage(params, "webhooks", "webhooks.manage", {}, async ({ project, base }) => {
    // Asked before the form, so nothing typed is lost.
    if (!(await readSecurity()).checked) redirect(confirmAt(`${base}/webhooks/new`));
    return (
      <NewWebhook base={base} environments={project.environments} chosen={await chosenEnvironment(project.slug)} />
    );
  });
}
