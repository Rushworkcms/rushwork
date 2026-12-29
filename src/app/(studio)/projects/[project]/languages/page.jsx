import { Languages } from "@/components/content/languages";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Languages" };

export default function LanguagesPage({ params }) {
  return projectPage(params, "languages", { list: "/languages" }, ({ list, ...data }) => (
    <Languages {...data} {...list} />
  ));
}
