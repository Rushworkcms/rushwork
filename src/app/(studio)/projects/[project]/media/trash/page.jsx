import { MediaColumns } from "@/components/content/media-space";
import { MediaTrash } from "@/components/content/media-trash";
import { readPlace } from "@/lib/media";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Trash" };

export default async function TrashPage({ params, searchParams }) {
  const { q, after } = readPlace(await searchParams);
  const filters = { ...(q && { q }), ...(after && { after }) };
  const query = new URLSearchParams({ trash: true, ...filters });
  return projectPage(params, "media", { list: `/media?${query}` }, ({ list }) => (
    <MediaColumns list={<MediaTrash list={list} filters={filters} />} />
  ));
}
