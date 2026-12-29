import "server-only";

import { cookies, headers } from "next/headers";
import { redirect } from "next/navigation";

import { Down } from "@/components/auth/down";
import { AppShell } from "@/components/studio/app-shell";
import { readProjects, readSession } from "@/lib/api-server";

/**
 * Checks the session and draws the shell. `project` adds the pages of one project.
 * This only decides what to draw. The Rust server checks the session again for everything it is asked.
 */
export async function StudioShell({ project, children }) {
  const session = await readSession();
  if (session.state === "down") return <Down requestId={session.requestId} />;
  if (session.state !== "in") {
    const next = encodeURIComponent((await headers()).get("x-path") ?? "/");
    redirect(session.state === "ended" ? `/sign-in?ended&next=${next}` : `/sign-in?next=${next}`);
  }
  if (session.person.two_step_missing) redirect("/protect-account");
  const narrow = (await cookies()).get("rushwork_sidebar")?.value === "narrow";
  const projects = project && (await readProjects()).projects.map(({ slug, name, state }) => ({ slug, name, state }));
  return (
    <AppShell startNarrow={narrow} person={session.person} project={project} projects={projects}>
      {children}
    </AppShell>
  );
}
