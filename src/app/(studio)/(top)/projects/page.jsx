import { Projects } from "@/components/project/projects";
import { readProjects, readSession } from "@/lib/api-server";

export const metadata = { title: "Projects" };

export default async function ProjectsPage({ searchParams }) {
  const { after, ask } = await searchParams;
  const [{ person }, { projects, deleted, more }] = await Promise.all([readSession(), readProjects(after)]);
  return (
    <Projects
      key={after}
      me={person.id}
      projects={projects}
      deleted={deleted}
      more={more}
      later={Boolean(after)}
      first={ask}
    />
  );
}
