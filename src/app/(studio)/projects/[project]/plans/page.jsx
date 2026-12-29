import { Plans } from "@/components/content/plans";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Planned" };

export default function PlansPage({ params }) {
  return projectPage(params, "planned changes", { list: "/plans" }, ({ list, ...data }) => (
    <Plans {...data} {...list} />
  ));
}
