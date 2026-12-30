import { Projects } from "@/components/project/projects";
import { readProjects, readSession } from "@/lib/api-server";

export const metadata = { title: "Projects" };

const known = (value, list) => (list.includes(value) ? value : undefined);

export default async function ProjectsPage({ searchParams }) {
  const { search, state, sort, after, ask } = await searchParams;
  const filters = {
    search: typeof search === "string" ? search.trim().slice(0, 80) : undefined,
    state: known(state, ["active", "archived", "suspended"]),
    sort: known(sort, ["created", "name"]),
    after: typeof after === "string" ? after : undefined,
  };
  const [{ person }, found] = await Promise.all([readSession(), readProjects(filters)]);
  return <Projects key={JSON.stringify(filters)} me={person.id} {...found} filters={filters} first={ask} />;
}
