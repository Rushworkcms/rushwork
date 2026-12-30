import { Webhook } from "@/components/project/webhook";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Webhook" };

export default async function WebhookPage({ params, searchParams }) {
  const { ask, before } = await searchParams;
  const after = typeof before === "string" ? `?before=${segment(before)}` : "";
  const reads = {
    detail: ({ webhook }) => `/webhooks/${segment(webhook)}`,
    list: ({ webhook }) => `/webhooks/${segment(webhook)}/messages${after}`,
  };
  return projectPage(params, "webhooks", reads, (data) => <Webhook {...data} before={before} first={ask} />);
}
