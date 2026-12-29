import { Roles } from "@/components/project/roles";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Roles" };

export default function RolesPage({ params }) {
  return projectPage(params, "roles", { list: "/roles" }, ({ list, ...data }) => <Roles {...data} {...list} />);
}
