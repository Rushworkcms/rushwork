import { TypeVersions } from "@/components/content/builder/versions";
import { segment } from "@/lib/project-page";
import { typePage } from "@/lib/type-page";

export const metadata = { title: "Versions" };

export default async function TypeVersionsPage({ params, searchParams }) {
  const { before } = await searchParams;
  const list = `/versions${before ? `?before=${segment(before)}` : ""}`;
  return typePage(params, { list, work: "/jobs" }, (data) => <TypeVersions {...data} />);
}
