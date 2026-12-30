import { Release } from "@/components/project/release";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Release" };

export default function ReleasePage({ params }) {
  const reads = { release: ({ release }) => `/releases/${segment(release)}`, list: "/types" };
  return projectPage(params, "releases", reads, ({ list, release, ...data }) => (
    <Release key={release.id} {...data} release={release} types={list.types} />
  ));
}
