import { AboutPlace, MediaFiles } from "@/components/content/media-files";
import { MediaColumns } from "@/components/content/media-space";
import { readPlace } from "@/lib/media";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Media" };

export default async function MediaPage({ params, searchParams }) {
  const { folder: _, trash: __, ...place } = readPlace(await searchParams);
  return projectPage(params, "media", { list: `/media?${new URLSearchParams(place)}` }, ({ list }) => (
    <MediaColumns list={<MediaFiles list={list} place={place} />} details={<AboutPlace list={list} place={place} />} />
  ));
}
