import { redirect } from "next/navigation";

import { ProjectLimits } from "@/components/installation/project-limits";
import { readSecurity, readServerLimits } from "@/lib/api-server";
import { confirmAt } from "@/lib/confirm";

export const metadata = { title: "Limits of a project" };

export default async function ProjectLimitsPage({ params }) {
  const limits = await readServerLimits((await params).project);
  // Asked before the form, so nothing typed is lost.
  if (!(await readSecurity()).checked) redirect(confirmAt(`/installation/projects/${limits.slug}/limits`));
  return <ProjectLimits {...limits} />;
}
