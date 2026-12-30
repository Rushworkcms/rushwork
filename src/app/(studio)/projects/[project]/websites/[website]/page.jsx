import { BesideList } from "@/components/layout/beside-list";
import { WebsiteList } from "@/components/project/lists";
import { Website } from "@/components/project/website";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Website" };

export default async function WebsitePage({ params, searchParams }) {
  const { ask } = await searchParams;
  const reads = { website: ({ website }) => `/websites/${segment(website)}` };
  return projectPage(params, "websites", reads, (data) => (
    <BesideList list={<WebsiteList params={params} open={data.website.id} />}>
      <Website {...data} first={ask} />
    </BesideList>
  ));
}
