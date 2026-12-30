import { BesideList } from "@/components/layout/beside-list";
import { Key } from "@/components/project/key";
import { KeyList } from "@/components/project/lists";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "API key" };

export default async function KeyPage({ params, searchParams }) {
  const { ask } = await searchParams;
  const reads = { detail: ({ key }) => `/keys/${segment(key)}`, usage: "/usage" };
  return projectPage(params, "API keys", reads, (data) => (
    <BesideList list={<KeyList params={params} open={data.detail.id} />}>
      <Key {...data} first={ask} />
    </BesideList>
  ));
}
