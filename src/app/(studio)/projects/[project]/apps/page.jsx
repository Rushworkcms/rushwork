import { Apps } from "@/components/project/apps";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Apps" };

export default function AppsPage({ params }) {
  return projectPage(params, "apps", { list: "/apps" }, ({ list, project, base }) => (
    <Apps project={project} base={base} apps={list.apps} />
  ));
}
