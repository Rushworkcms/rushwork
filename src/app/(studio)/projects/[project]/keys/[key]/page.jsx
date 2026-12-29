import { Key } from "@/components/project/key";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "API key" };

export default async function KeyPage({ params, searchParams }) {
  const { ask } = await searchParams;
  const reads = { detail: ({ key }) => `/keys/${segment(key)}` };
  return projectPage(params, "API keys", reads, (data) => <Key {...data} first={ask} />);
}
