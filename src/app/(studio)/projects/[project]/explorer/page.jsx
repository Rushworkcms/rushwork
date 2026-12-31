import { Explorer } from "@/components/project/explorer";
import { readProject } from "@/lib/api-server";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { explorerAddresses } from "@/lib/explorer-addresses";
import { projectPage, Refused } from "@/lib/project-page";

export const metadata = { title: "API explorer" };

export default async function ExplorerPage({ params, searchParams }) {
  const { address } = await searchParams;
  return projectPage(params, "the explorer", { list: "/languages" }, async ({ project, base, list }) => {
    if (!project.permissions.includes("content.read"))
      return <Refused reason="permission_denied" part="the explorer" />;
    const environment = await chosenEnvironment(project.slug);
    const archived = project.environments.some(({ kind, archived_at }) => kind === environment && archived_at);
    // The types as this environment has them. An archived one answers nothing.
    const types = archived ? null : await readProject(project.slug, `/types?environment=${environment}`);
    const addresses = explorerAddresses();
    return (
      <Explorer
        // A pass belongs to one environment.
        key={environment}
        project={project}
        base={base}
        environment={environment}
        archived={archived}
        types={(types?.data?.types ?? []).map(({ kind, key, name, fields }) => ({
          ...{ kind, key, name },
          // Websites are told that a private field does not exist, so the page says the same.
          fields: fields.filter(({ retired_at, settings }) => !retired_at && !settings?.private).map(({ key }) => key),
        }))}
        languages={list.languages.map(({ code, main }) => ({ code, main }))}
        addresses={addresses}
        current={addresses.find(({ id }) => id === address) ?? addresses[0]}
      />
    );
  });
}
