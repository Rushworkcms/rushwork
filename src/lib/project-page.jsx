import "server-only";

import Link from "next/link";
import { notFound } from "next/navigation";

import { State } from "@/components/layout/state";
import { Button } from "@/components/ui/button";
import { readProject } from "@/lib/api-server";

const ToProjects = ({ variant = "primary" }) => (
  <Button asChild variant={variant}>
    <Link href="/projects">Go to your projects</Link>
  </Button>
);

/** Why a project, or a part of it, does not open. */
export function Refused({ reason, part }) {
  if (reason === "project_suspended") {
    return (
      <State
        title="This project is suspended"
        text="The person who runs this Rushwork server closed it for everyone in it. Nothing was erased. Ask them to open it again."
      >
        <ToProjects />
      </State>
    );
  }
  if (reason === "two_step_required") {
    return (
      <State
        title="Turn on two-step codes to open this project"
        text="Your role can let people in or close the project, so it needs two-step codes. It takes an authenticator app on your phone."
      >
        <Button asChild variant="primary">
          <Link href="/account/security/authenticator">Set up two-step codes</Link>
        </Button>
        <ToProjects variant="secondary" />
      </State>
    );
  }
  if (reason === "project_archived") {
    return (
      <State
        title="Nothing can be added here now"
        text="This project is archived. An owner can reopen it in the settings, and then this page works again."
      >
        <ToProjects />
      </State>
    );
  }
  if (reason === "permission_denied") {
    return (
      <State
        title={`You cannot open ${part ?? "this page"}`}
        text="Your role in this project does not include it. An owner or admin of the project can give you another role."
      >
        <ToProjects />
      </State>
    );
  }
  notFound();
}

/**
 * Reads the project and the lists that a page needs, then shows `render({ project, base, ...lists })`.
 * `reads` maps a name to a path below the project.
 */
export async function projectPage(params, part, reads, render) {
  const { project: slug, ...ids } = await params;
  const names = Object.keys(reads);
  const [project, ...lists] = await Promise.all([
    readProject(slug),
    ...names.map((name) => readProject(slug, typeof reads[name] === "function" ? reads[name](ids) : reads[name])),
  ]);
  const refused = [project, ...lists].find((answer) => answer.refused);
  if (refused) return <Refused reason={refused.refused} part={part} />;
  const data = Object.fromEntries(names.map((name, index) => [name, lists[index].data]));
  return render({ project: project.data, base: `/projects/${project.data.slug}`, ...data });
}

/** For a page that only adds something: `render` when this person may do that now, or else the reason why not. */
export const addingPage = (params, part, permission, reads, render) =>
  projectPage(params, part, reads, (data) => {
    if (data.project.state === "archived") return <Refused reason="project_archived" />;
    if (permission && !data.project.permissions.includes(permission)) return <Refused reason="permission_denied" />;
    return render(data);
  });

/** A page of the settings, for those who may change them. */
export const settingsPage = (params, reads, render) =>
  projectPage(params, "the settings", reads, (data) =>
    data.project.owner || data.project.permissions.includes("project.settings.update") ? (
      render(data)
    ) : (
      <Refused reason="permission_denied" part="the settings" />
    ),
  );

/** For an ID in the address, so it can never become another path of the API. */
export const segment = (id) => encodeURIComponent(id);
