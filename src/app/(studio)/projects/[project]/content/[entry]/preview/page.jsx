import { notFound } from "next/navigation";

import { EntryPreview } from "@/components/content/preview";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Preview" };

export default async function PreviewPage({ params, searchParams }) {
  const { language } = await searchParams;
  const reads = {
    languages: "/languages",
    environments: "/environments",
    entry: ({ entry }) => `/entries/${segment(entry)}`,
  };
  return projectPage(params, "content", reads, ({ base, languages, environments, entry }) => {
    const places = environments.environments.filter((place) => place.preview_origin && !place.archived_at);
    if (!places.length || entry.deleted_at) notFound();
    const known = languages.languages.find(({ code }) => code === language) ?? languages.languages.find((l) => l.main);
    return <EntryPreview base={base} entry={entry} language={known.code} environments={places} />;
  });
}
