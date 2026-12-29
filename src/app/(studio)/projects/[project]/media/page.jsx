import { MediaLibrary } from "@/components/content/media-library";
import { MEDIA_KINDS } from "@/lib/media";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Media" };

const one = (value) => (typeof value === "string" && value ? value : undefined);

export default async function MediaPage({ params, searchParams }) {
  const given = await searchParams;
  const filters = {
    q: one(given.q),
    after: one(given.after),
    kinds: given.kinds in MEDIA_KINDS ? given.kinds : undefined,
  };
  const query = new URLSearchParams(Object.entries(filters).filter(([, value]) => value));
  return projectPage(params, "media", { list: `/media?${query}` }, ({ list, ...data }) => (
    <MediaLibrary {...data} {...list} filters={filters} />
  ));
}
