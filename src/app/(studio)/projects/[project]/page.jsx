import { Overview } from "@/components/project/overview";
import { projectPage } from "@/lib/project-page";

export default function OverviewPage({ params }) {
  return projectPage(params, "this project", { overview: "/overview" }, (data) => <Overview {...data} />);
}
