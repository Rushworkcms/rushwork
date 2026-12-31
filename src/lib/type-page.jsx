import "server-only";

import { notFound } from "next/navigation";

import { readProject } from "@/lib/api-server";
import { projectPage, Refused } from "@/lib/project-page";
import { findType } from "@/lib/types";

/**
 * A page of one content type: `render({ project, base, type, types, kinds, draft, ...lists })`.
 * `reads` maps a name to what follows the type in the address of the API. `draft` is null when nobody works on one.
 */
export async function typePage(params, reads, render) {
  const { type: word } = await params;
  const lists = { list: "/types", registry: "/field-kinds" };
  return projectPage(params, "content types", lists, async ({ list, registry, ...data }) => {
    const type = findType(list.types, word);
    if (!type) notFound();
    const read = (path) => readProject(data.project.slug, `/types/${type.id}${path}`);
    const hasDraft = list.drafts.some(({ type_id }) => type_id === type.id);
    const names = Object.keys(reads);
    const [draft, ...found] = await Promise.all([
      // Somebody may have published it since the list was read.
      hasDraft ? read("/draft").then(({ data }) => data ?? null) : null,
      ...names.map((name) => read(reads[name])),
    ]);
    const refused = found.find((answer) => answer.refused);
    if (refused) return <Refused reason={refused.refused} part="content types" />;
    const more = Object.fromEntries(names.map((name, index) => [name, found[index].data]));
    return render({ ...data, type, types: list.types, kinds: registry.kinds, draft, ...more });
  });
}
