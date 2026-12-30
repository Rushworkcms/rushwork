import { Usage } from "@/components/project/usage";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Usage" };

export default function UsagePage({ params }) {
  return projectPage(params, "the usage", { usage: "/usage" }, (data) => <Usage {...data} />);
}
