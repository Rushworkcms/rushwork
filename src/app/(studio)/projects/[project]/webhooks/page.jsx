import { Webhooks } from "@/components/project/webhooks";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Webhooks" };

export default function WebhooksPage({ params }) {
  return projectPage(params, "webhooks", { list: "/webhooks" }, async ({ list, ...data }) => (
    <Webhooks {...data} {...list} environment={await chosenEnvironment(data.project.slug)} />
  ));
}
