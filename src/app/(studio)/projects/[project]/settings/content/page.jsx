import { ContentDefaults } from "@/components/project/content-defaults";
import { settingsPage } from "@/lib/project-page";

export const metadata = { title: "Content defaults" };

export default function ContentDefaultsPage({ params }) {
  const reads = { settings: "/settings", list: "/languages" };
  return settingsPage(params, reads, ({ project, base, settings, list }) => (
    <ContentDefaults project={project} base={base} saved={settings.content} languages={list.languages} />
  ));
}
