import { connection } from "next/server";

import { OneEnvironment } from "@/components/project/environment";
import { readProject } from "@/lib/api-server";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Environment" };

/** The roles that hold all of these permissions, by name. */
const named = (roles, needed) =>
  roles
    .filter(({ owner, permissions }) => owner || needed.every((one) => permissions.includes(one)))
    .map(({ name }) => name);

export default async function EnvironmentPage({ params }) {
  await connection();
  const now = Date.now();
  const reads = { environment: ({ environment }) => `/environments/${segment(environment)}` };
  return projectPage(params, "environments", reads, async ({ project, base, environment }) => {
    const { kind } = environment;
    // The page shows what the person may see. The rest is only a number, or missing.
    const read = async (permission, path) =>
      project.permissions.includes(permission) ? (await readProject(project.slug, path)).data : undefined;
    // The page of development looks ahead to production. The others look back to development.
    const to = kind === "development" ? "production" : kind;
    const target = project.environments.find((place) => place.kind === to);
    const [websites, keys, roles, differences] = await Promise.all([
      read("websites.read", "/websites"),
      read("keys.read", "/keys"),
      read("members.read", "/roles"),
      target.archived_at ? undefined : read("content.read", `/environments/${target.id}/promotions?from=development`),
    ]);
    const open = keys?.keys.filter((key) => key.environment === kind && !(new Date(key.ends_at ?? now) < now));
    const more = kind === "production" ? "_production" : null;
    const holders = (permission) => named(roles.roles, [permission, more && permission + more].filter(Boolean));
    return (
      <OneEnvironment
        project={project}
        base={base}
        environment={environment}
        differences={differences}
        websites={websites?.websites.filter((website) => website.environment === kind)}
        keys={
          open && {
            secret: open.filter((key) => key.kind === "secret").length,
            open: open.filter((key) => key.kind === "public").length,
            last_used_at: open
              .map(({ last_used_at }) => last_used_at)
              .filter(Boolean)
              .sort()
              .at(-1),
          }
        }
        roles={roles && { publish: holders("content.publish"), keys: holders("keys.manage") }}
      />
    );
  });
}
