import { General } from "@/components/project/general";
import { readSession } from "@/lib/api-server";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "General" };

export default async function GeneralPage({ params, searchParams }) {
  const [{ ask }, { person }] = await Promise.all([searchParams, readSession()]);
  return projectPage(params, "the settings", {}, ({ project, base }) =>
    project.owner || project.permissions.includes("project.settings.update") ? (
      <General project={project} base={base} me={person.id} first={ask} />
    ) : (
      <Refused reason="permission_denied" part="the settings" />
    ),
  );
}
