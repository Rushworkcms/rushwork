import { Website } from "@/components/project/website";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Website" };

export default function WebsitePage({ params }) {
  const reads = { website: ({ website }) => `/websites/${segment(website)}` };
  return projectPage(params, "websites", reads, (data) => <Website {...data} />);
}
