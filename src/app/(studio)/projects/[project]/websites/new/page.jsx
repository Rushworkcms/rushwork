import { AddWebsite } from "@/components/project/add-website";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Add a website" };

export default function AddWebsitePage({ params }) {
  return projectPage(params, "websites", { list: "/environments" }, ({ project, base, list }) =>
    project.permissions.includes("websites.manage") ? (
      <AddWebsite base={base} {...list} />
    ) : (
      <Refused reason="permission_denied" part="this page" />
    ),
  );
}
