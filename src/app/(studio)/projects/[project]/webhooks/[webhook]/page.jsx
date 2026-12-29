import { Webhook } from "@/components/project/webhook";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Webhook" };

export default async function WebhookPage({ params, searchParams }) {
  const { ask, before } = await searchParams;
  const after = typeof before === "string" ? `?before=${segment(before)}` : "";
  const reads = {
    detail: ({ webhook }) => `/webhooks/${segment(webhook)}`,
    list: ({ webhook }) => `/webhooks/${segment(webhook)}/messages${after}`,
    places: "/environments",
  };
  return projectPage(params, "webhooks", reads, ({ places, ...data }) => (
    <Webhook {...data} {...places} before={before} first={ask} />
  ));
}
