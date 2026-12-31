import { notFound } from "next/navigation";

import { AboutPlace, MediaFiles } from "@/components/content/media-files";
import { MediaColumns } from "@/components/content/media-space";
import { readPlace } from "@/lib/media";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Folder" };

export default async function FolderPage({ params, searchParams }) {
  const { folder } = await params;
  const { unfiled: _, trash: __, ...place } = readPlace({ ...(await searchParams), folder });
  if (!place.folder) notFound();
  const reads = { tree: "/media/folders", list: `/media?${new URLSearchParams(place)}` };
  return projectPage(params, "media", reads, ({ tree, list }) => {
    if (!tree.folders.some(({ id }) => id === folder)) notFound();
    return (
      <MediaColumns
        list={<MediaFiles list={list} place={place} />}
        details={<AboutPlace list={list} place={place} />}
      />
    );
  });
}
