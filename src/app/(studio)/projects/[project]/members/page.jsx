import { Members } from "@/components/project/members";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Members" };

export default async function MembersPage({ params, searchParams }) {
  const { after } = await searchParams;
  const path = `/members${after ? `?after=${segment(after)}` : ""}`;
  return projectPage(params, "members", { list: path }, ({ project, base, list }) => (
    <Members project={project} base={base} {...list} later={Boolean(after)} />
  ));
}
