import { Role } from "@/components/project/role";
import { addingPage } from "@/lib/project-page";

export const metadata = { title: "Create role" };

export default function NewRolePage({ params }) {
  return addingPage(params, "roles", "roles.manage", {}, (data) => <Role {...data} />);
}
