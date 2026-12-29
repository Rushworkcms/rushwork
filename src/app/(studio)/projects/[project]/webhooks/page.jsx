import { Webhooks } from "@/components/project/webhooks";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Webhooks" };

export default function WebhooksPage({ params }) {
  return projectPage(params, "webhooks", { list: "/webhooks" }, ({ list, ...data }) => (
    <Webhooks {...data} {...list} />
  ));
}
