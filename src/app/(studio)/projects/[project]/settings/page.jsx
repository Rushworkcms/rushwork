import { General } from "@/components/project/general";
import { readSession } from "@/lib/api-server";
import { settingsPage } from "@/lib/project-page";

export const metadata = { title: "Settings" };

export default async function SettingsPage({ params, searchParams }) {
  const [{ ask }, { person }] = await Promise.all([searchParams, readSession()]);
  return settingsPage(params, {}, (data) => <General {...data} me={person.id} first={ask} />);
}
