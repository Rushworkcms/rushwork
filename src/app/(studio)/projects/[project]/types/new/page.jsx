import { NewType } from "@/components/content/content-types";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Create a content type" };

export default function NewTypePage({ params }) {
  return projectPage(params, "content types", {}, ({ project, base }) =>
    project.permissions.includes("types.manage") ? (
      <NewType base={base} />
    ) : (
      <Refused reason="permission_denied" part="this page" />
    ),
  );
}
