import { notFound } from "next/navigation";

import { StudioShell } from "@/components/studio/studio-shell";
import { ProjectNote } from "@/components/project/project-note";
import { readProject, readSession } from "@/lib/api-server";

export async function generateMetadata({ params }) {
  // Without a session there is no name to show, and the shell sends the person to the sign-in page.
  if ((await readSession()).state !== "in") return {};
  const { data } = await readProject((await params).project);
  return data ? { title: { default: data.name, template: `%s · ${data.name}` } } : {};
}

export default async function ProjectLayout({ params, children }) {
  const signedIn = (await readSession()).state === "in";
  const { data, refused } = signedIn ? await readProject((await params).project) : {};
  // Decided here and not in the page, because the page is already on its way when it finds out, and then the status is 200.
  if (refused === "not_found") notFound();
  // A project that does not open keeps the plain shell. The page below says why.
  return (
    <StudioShell project={data}>
      {data?.state === "archived" && <ProjectNote owner={data.owner} base={`/projects/${data.slug}`} />}
      {children}
    </StudioShell>
  );
}
