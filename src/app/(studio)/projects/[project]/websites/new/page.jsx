import { AddWebsite } from "@/components/project/add-website";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Add a website" };

export default function AddWebsitePage({ params }) {
  return projectPage(params, "websites", {}, async ({ project, base }) =>
    project.permissions.includes("websites.manage") ? (
      <AddWebsite base={base} environments={project.environments} chosen={await chosenEnvironment(project.slug)} />
    ) : (
      <Refused reason="permission_denied" part="this page" />
    ),
  );
}
