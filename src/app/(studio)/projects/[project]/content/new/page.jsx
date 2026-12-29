import { notFound } from "next/navigation";

import { ChooseType } from "@/components/content/entries";
import { EntryEditor } from "@/components/content/entry-editor";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "New entry" };

export default async function NewEntryPage({ params, searchParams }) {
  const { type: key } = await searchParams;
  return projectPage(params, "content", { types: "/types", languages: "/languages" }, (data) => {
    const { project, base, types, languages } = data;
    if (!project.permissions.includes("content.create")) {
      return <Refused reason="permission_denied" part="this page" />;
    }
    const open = types.types.filter(({ kind, entries }) => kind === "collection" || (kind === "single" && !entries));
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
        start={{ number: 0, document: {} }}
      />
    );
  });
}
