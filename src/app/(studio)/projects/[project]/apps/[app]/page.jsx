import { notFound } from "next/navigation";

import { App } from "@/components/project/apps";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "App" };

export default async function AppPage({ params, searchParams }) {
  const [{ app: id }, { ask }] = await Promise.all([params, searchParams]);
  return projectPage(params, "apps", { list: "/apps" }, ({ project, base, list }) => {
    const app = list.apps.find((app) => app.id === id);
    if (!app) notFound();
    return <App project={project} base={base} app={app} mayHave={list.may_have} first={ask} />;
  });
}
