import { EntryEditor } from "@/components/content/entry-editor";
import { readProject } from "@/lib/api-server";
import { projectPage, Refused, segment } from "@/lib/project-page";

export const metadata = { title: "Entry" };

export default async function EntryPage({ params, searchParams }) {
  const { language } = await searchParams;
  const reads = {
    types: "/types",
    languages: "/languages",
    environments: "/environments",
    entry: ({ entry }) => `/entries/${segment(entry)}`,
    uses: ({ entry }) => `/entries/${segment(entry)}/uses`,
  };
  return projectPage(
    params,
    "content",
    reads,
    async ({ project, base, types, languages, environments, entry, uses }) => {
      const known = languages.languages.map(({ code }) => code);
      const chosen = known.includes(language) ? language : languages.languages.find(({ main }) => main).code;
      const start = await readProject(project.slug, `/entries/${entry.id}/document?language=${chosen}`);
      if (start.refused) return <Refused reason={start.refused} part="content" />;
      return (
        <EntryEditor
          key={`${entry.id} ${chosen}`}
          project={project}
          base={base}
          type={types.types.find(({ key }) => key === entry.type)}
          types={types.types}
          languages={languages.languages}
          language={chosen}
          environments={environments.environments.filter((place) => !place.archived_at)}
          entry={entry}
          uses={uses}
          start={start.data}
        />
      );
    },
  );
}
