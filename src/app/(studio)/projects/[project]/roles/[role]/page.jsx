import { notFound } from "next/navigation";

import { Role } from "@/components/project/role";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Role" };

export default async function RolePage({ params }) {
  const { role: id } = await params;
  return projectPage(params, "roles", { list: "/roles" }, ({ list, ...data }) => {
    const role = list.roles.find((role) => role.id === id);
    if (!role) notFound();
    return <Role {...data} role={role} />;
  });
}
