import { MediaFile } from "@/components/content/media-file";
import { MediaFiles } from "@/components/content/media-files";
import { MediaColumns } from "@/components/content/media-space";
import { MediaTrash } from "@/components/content/media-trash";
import { readPlace } from "@/lib/media";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "File" };

const at = (part) => (ids) => `/media/${segment(ids.file)}${part}`;
/** What each tab reads besides the file. */
const TABS = {
  details: {},
  usage: { uses: at("/uses"), versions: at("/versions"), types: "/types" },
  activity: { activity: at("/activity") },
};

export default async function FilePage({ params, searchParams }) {
  const given = await searchParams;
  const tab = Object.hasOwn(TABS, given.tab ?? "") ? given.tab : "details";
  const place = readPlace(given);
  const reads = {
    file: at(""),
    list: `/media?${new URLSearchParams(place)}`,
    languages: "/languages",
    ...TABS[tab],
  };
  return projectPage(params, "media", reads, ({ file, list, languages, uses, versions, types, activity }) => (
    <MediaColumns
      open
      list={
        place.trash ? (
          <MediaTrash list={list} filters={{ q: place.q, after: place.after }} open={file.id} />
        ) : (
          <MediaFiles list={list} place={place} open={file.id} />
        )
      }
      details={
        <MediaFile
          key={file.id}
          {...{ file, list, place, tab, uses }}
          languages={languages.languages}
          versions={versions?.versions}
          types={types?.types}
          activity={activity?.events}
        />
      }
    />
  ));
}
