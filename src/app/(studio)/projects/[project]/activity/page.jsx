import { ProjectActivity } from "@/components/project/project-activity";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Activity" };

export default async function ActivityPage({ params, searchParams }) {
  const { before } = await searchParams;
  const path = `/activity${before ? `?before=${segment(before)}` : ""}`;
  return projectPage(params, "the activity", { activity: path }, ({ base, activity }) => (
    <ProjectActivity base={base} {...activity} later={Boolean(before)} />
  ));
}
