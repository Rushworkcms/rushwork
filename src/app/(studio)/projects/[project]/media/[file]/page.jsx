import { MediaFile } from "@/components/content/media-file";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "File" };

export default async function FilePage({ params }) {
  const reads = {
    file: ({ file }) => `/media/${segment(file)}`,
    uses: ({ file }) => `/media/${segment(file)}/uses`,
    types: "/types",
    languages: "/languages",
  };
  return projectPage(params, "media", reads, ({ types, languages, ...data }) => (
    <MediaFile {...data} types={types.types} languages={languages.languages} />
  ));
}
