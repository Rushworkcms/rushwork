import { Releases } from "@/components/project/releases";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Releases" };

export default async function ReleasesPage({ params, searchParams }) {
  const { before } = await searchParams;
  const path = `/releases${before ? `?before=${segment(before)}` : ""}`;
  return projectPage(params, "releases", { list: path }, ({ list, ...data }) => (
    <Releases {...data} {...list} later={Boolean(before)} />
  ));
}
