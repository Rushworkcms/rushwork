import { ContentTypes } from "@/components/content/content-types";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Content types" };

export default function TypesPage({ params }) {
  return projectPage(params, "content types", { list: "/types" }, ({ list, ...data }) => (
    <ContentTypes {...data} {...list} />
  ));
}
