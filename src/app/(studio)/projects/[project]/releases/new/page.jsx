import { NewRelease } from "@/components/project/new-release";
import { readProject } from "@/lib/api-server";
import { mayRelease } from "@/lib/permissions";
import { addingPage, Refused, segment } from "@/lib/project-page";

export const metadata = { title: "New release" };

export default async function NewReleasePage({ params, searchParams }) {
  const { from: wantedFrom, to: wantedTo, again } = await searchParams;
  return addingPage(params, "releases", null, { list: "/types" }, async ({ project, base, list }) => {
    const places = project.environments.filter((place) => !place.archived_at).map(({ kind }) => kind);
    const targets = places.filter((kind) => {
      const { entries, types } = mayRelease(project, kind);
      return entries || types;
    });
    if (!targets.length) return <Refused reason="permission_denied" part="this page" />;
    // Production comes first in the list.
    const to = targets.includes(wantedTo) ? wantedTo : targets[0];
    const sources = places.filter((kind) => kind !== to);
    const from = sources.includes(wantedFrom) ? wantedFrom : sources.at(-1);
    const target = project.environments.find(({ kind }) => kind === to);
    const [differences, before] = await Promise.all([
      readProject(project.slug, `/environments/${target.id}/promotions?from=${from}`),
      again && readProject(project.slug, `/releases/${segment(again)}`),
    ]);
    if (differences.refused) return <Refused reason={differences.refused} part="releases" />;
    return (
      <NewRelease
        project={project}
        base={base}
        sources={places}
        targets={targets}
        from={from}
        to={to}
        differences={differences.data}
        types={list.types}
        again={before?.data}
      />
    );
  });
}
