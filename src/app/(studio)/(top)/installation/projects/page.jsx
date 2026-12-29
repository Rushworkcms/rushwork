import { ServerProjects } from "@/components/installation/server-projects";
import { readServerProjects } from "@/lib/api-server";

export const metadata = { title: "Projects on this server" };

export default async function ServerProjectsPage({ searchParams }) {
  const { after, ask } = await searchParams;
  return <ServerProjects key={after} {...await readServerProjects(after)} later={Boolean(after)} first={ask} />;
}
