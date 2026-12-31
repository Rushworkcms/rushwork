import { notFound } from "next/navigation";

import { Versions } from "@/components/content/versions";
import { readProject } from "@/lib/api-server";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Earlier versions" };

export default async function VersionsPage({ params, searchParams }) {
  const { language = "", number, before } = await searchParams;
  const of = `language=${segment(language)}`;
  const reads = {
    types: "/types",
    entry: ({ entry }) => `/entries/${segment(entry)}`,
    list: ({ entry }) => `/entries/${segment(entry)}/versions?${of}${before ? `&before=${segment(before)}` : ""}`,
    newest: ({ entry }) => `/entries/${segment(entry)}/document?${of}&blocks=true`,
  };
  return projectPage(params, "content", reads, async ({ types, list, entry, newest, ...data }) => {
    if (!newest.number) notFound();
    const wanted = number ?? newest.number;
    const at = `/entries/${entry.id}/document?${of}&blocks=true&number=${segment(wanted)}`;
    const chosen =
      String(wanted) === String(newest.number) ? { data: newest } : await readProject(data.project.slug, at);
    if (chosen.refused) notFound();
    return (
      <Versions
        {...data}
        {...list}
        entry={entry}
        type={types.types.find(({ key }) => key === entry.type)}
        types={types.types}
        language={language}
        chosen={chosen.data}
        newest={newest}
      />
    );
  });
}
