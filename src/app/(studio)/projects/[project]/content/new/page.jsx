import { notFound } from "next/navigation";

import { ChooseType } from "@/components/content/entries";
import { EntryEditor } from "@/components/content/entry-editor";
import { addingPage } from "@/lib/project-page";
import { startValues } from "@/lib/types";

export const metadata = { title: "New entry" };

export default async function NewEntryPage({ params, searchParams }) {
  const { type: key } = await searchParams;
  const reads = { types: "/types", languages: "/languages" };
  return addingPage(params, "content", "content.create", reads, ({ project, base, types, languages }) => {
    const open = types.types.filter(
      ({ kind, entries, archived_at }) => !archived_at && (kind === "collection" || (kind === "single" && !entries)),
    );
    if (!key && open.length !== 1) return <ChooseType base={base} types={open} />;
    const type = key ? open.find((type) => type.key === key) : open[0];
    if (!type) notFound();
    return (
      <EntryEditor
        key={type.key}
        project={project}
        base={base}
        type={type}
        types={types.types}
        languages={languages.languages}
        language={languages.languages.find(({ main }) => main).code}
        start={{ number: 0, document: startValues(type) }}
      />
    );
  });
}
