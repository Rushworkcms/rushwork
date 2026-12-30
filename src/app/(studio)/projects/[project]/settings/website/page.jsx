import { WebsiteDefaults } from "@/components/project/website-defaults";
import { settingsPage } from "@/lib/project-page";

export const metadata = { title: "Website defaults" };

export default function WebsiteDefaultsPage({ params }) {
  const reads = { settings: "/settings", list: "/languages" };
  return settingsPage(params, reads, ({ project, base, settings, list }) => (
    <WebsiteDefaults project={project} base={base} saved={settings.website} languages={list.languages} />
  ));
}
