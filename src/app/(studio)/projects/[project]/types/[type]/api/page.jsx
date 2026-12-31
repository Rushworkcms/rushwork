import { notFound } from "next/navigation";

import { TypeApi } from "@/components/content/builder/type-api";
import { readProject } from "@/lib/api-server";
import { listed } from "@/lib/type-changes";
import { typePage } from "@/lib/type-page";

export const metadata = { title: "API of a content type" };

/** The forms that somebody can look at, as `[value, name]`. Environments with the same version are one. */
function formsOf(draft, environments) {
  const versions = [...new Set(environments.map(({ version }) => version))];
  const released = versions.map((version) => {
    const places = environments.filter((one) => one.version === version).map(({ environment }) => environment);
    return [places[0], `${version ? `Version ${version}` : "The released form"}, ${listed(places)}`];
  });
  return [...(draft ? [["draft", "Draft"]] : []), ...released];
}

export default async function TypeApiPage({ params, searchParams }) {
  const { of } = await searchParams;
  return typePage(params, { uses: "/uses" }, async ({ draft, uses, ...data }) => {
    const { project, type } = data;
    const closed = project.environments.filter(({ archived_at }) => archived_at).map(({ kind }) => kind);
    const forms = formsOf(
      draft,
      uses.environments.filter(
        // Before the first version there is nothing in development.
        ({ environment, version }) => !closed.includes(environment) && (version || environment !== "development"),
      ),
    );
    const chosen = forms.some(([value]) => value === of) ? of : (forms[0]?.[0] ?? "");
    const there = chosen !== "draft" && chosen !== "development" && chosen;
    const query = chosen === "draft" ? "?draft=true" : there ? `?environment=${there}` : "";
    const [schema, languages, released] = await Promise.all([
      readProject(project.slug, `/types/${type.id}/schema${query}`),
      readProject(project.slug, "/languages"),
      there ? readProject(project.slug, `/types?environment=${there}`) : null,
    ]);
    const types = released?.data?.types ?? data.types;
    const shown = chosen === "draft" ? { ...type, fields: draft.fields } : types.find(({ id }) => id === type.id);
    // Somebody published or released it between these reads.
    if (!shown || !schema.data) notFound();
    const language = languages.data?.languages.find(({ main }) => main)?.code ?? "en";
    return <TypeApi {...data} {...{ types, shown, language, forms, chosen }} schema={schema.data} />;
  });
}
