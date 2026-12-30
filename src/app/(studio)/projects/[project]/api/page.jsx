import { ApiSettings } from "@/components/project/api-settings";
import { readProject } from "@/lib/api-server";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "API" };

export default function ApiPage({ params }) {
  return projectPage(params, "the API", { usage: "/usage" }, async ({ project, base, usage }) => {
    const { slug, permissions } = project;
    const may = (permission) => permissions.includes(permission);
    if (!may("keys.read") && !may("content.read")) return <Refused reason="permission_denied" part="the API" />;
    const [environment, keys, websites] = await Promise.all([
      chosenEnvironment(slug),
      may("keys.read") && readProject(slug, "/keys"),
      may("websites.read") && readProject(slug, "/websites"),
    ]);
    const of = (rows) => rows?.filter((row) => row.environment === environment);
    return (
      <ApiSettings
        project={project}
        base={base}
        environment={environment}
        most={usage.requests.most}
        keys={of(keys?.data?.keys)}
        websites={of(websites?.data?.websites)}
      />
    );
  });
}
