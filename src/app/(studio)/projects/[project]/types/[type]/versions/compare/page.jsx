import { notFound } from "next/navigation";

import { CompareVersions } from "@/components/content/builder/versions";
import { readProject } from "@/lib/api-server";
import { segment } from "@/lib/project-page";
import { typePage } from "@/lib/type-page";

export const metadata = { title: "Compare" };

export default async function ComparePage({ params, searchParams }) {
  const { older, newer } = await searchParams;
  return typePage(params, { list: "/versions" }, async ({ draft, list, ...data }) => {
    const { project, type } = data;
    const nameOf = (value) => (value === "draft" ? "Draft" : `Version ${value}`);
    const numbers = list.versions.map(({ number }) => String(number));
    const read = async (value) => {
      if (value === "draft") return draft?.fields;
      if (!/^\d{1,9}$/.test(value ?? "")) return undefined;
      return (await readProject(project.slug, `/types/${type.id}/versions/${segment(value)}`)).data?.fields;
    };
    const sides = [older ?? numbers[1] ?? numbers[0], newer ?? (draft ? "draft" : numbers[0])];
    const fields = await Promise.all(sides.map(read));
    if (fields.some((found) => !found)) notFound();
    const [first, second] = sides.map((value, index) => ({ value, name: nameOf(value), fields: fields[index] }));
    const known = [...new Set([...(draft ? ["draft"] : []), ...numbers, ...sides])];
    return (
      <CompareVersions {...data} older={first} newer={second} offered={known.map((value) => [value, nameOf(value)])} />
    );
  });
}
