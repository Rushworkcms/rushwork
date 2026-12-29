import { Websites } from "@/components/project/websites";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Websites" };

export default function WebsitesPage({ params }) {
  return projectPage(params, "websites", { list: "/websites" }, ({ list, ...data }) => (
    <Websites {...data} {...list} />
  ));
}
