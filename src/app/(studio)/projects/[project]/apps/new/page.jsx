import { redirect } from "next/navigation";

import { NewApp } from "@/components/project/apps";
import { readSecurity } from "@/lib/api-server";
import { confirmAt } from "@/lib/confirm";
import { addingPage } from "@/lib/project-page";

export const metadata = { title: "Add an app" };

export default function NewAppPage({ params }) {
  return addingPage(params, "apps", "apps.manage", { list: "/apps" }, async ({ project, base, list }) => {
    // Asked before the form, so nothing typed is lost.
    if (!(await readSecurity()).checked) redirect(confirmAt(`${base}/apps/new`));
    return <NewApp project={project} base={base} mayHave={list.may_have} />;
  });
}
