import { Environments } from "@/components/project/environments";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Environments" };

export default function EnvironmentsPage({ params }) {
  return projectPage(params, "environments", { list: "/environments" }, ({ list, ...data }) => (
    <Environments {...data} {...list} />
  ));
}
