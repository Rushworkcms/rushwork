import { Role } from "@/components/project/role";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "Create role" };

export default function NewRolePage({ params }) {
  return projectPage(params, "roles", {}, (data) =>
    data.project.permissions.includes("roles.manage") ? (
      <Role {...data} />
    ) : (
      <Refused reason="permission_denied" part="this page" />
    ),
  );
}
