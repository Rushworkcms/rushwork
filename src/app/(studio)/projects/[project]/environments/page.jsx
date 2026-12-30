import { Environments } from "@/components/project/environments";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Environments" };

export default function EnvironmentsPage({ params }) {
  return projectPage(params, "environments", { list: "/environments" }, async ({ list, ...data }) => (
    <Environments {...data} {...list} chosen={await chosenEnvironment(data.project.slug)} />
  ));
}
