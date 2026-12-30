import { AddWebsite } from "@/components/project/add-website";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { addingPage } from "@/lib/project-page";

export const metadata = { title: "Add a website" };

export default function AddWebsitePage({ params }) {
  return addingPage(params, "websites", "websites.manage", {}, async ({ project, base }) => (
    <AddWebsite base={base} environments={project.environments} chosen={await chosenEnvironment(project.slug)} />
  ));
}
