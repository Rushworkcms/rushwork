import { WebsiteList } from "@/components/project/lists";

export const metadata = { title: "Websites" };

export default function WebsitesPage({ params }) {
  return <WebsiteList params={params} />;
}
