import { Invitations } from "@/components/project/invitations";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Invitations" };

export default function InvitationsPage({ params }) {
  return projectPage(params, "invitations", { list: "/invitations", roles: "/roles" }, ({ list, roles, ...data }) => (
    <Invitations {...data} {...list} {...roles} />
  ));
}
