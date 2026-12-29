import { notFound } from "next/navigation";

import { ContentType } from "@/components/content/content-type";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Content type" };

export default async function TypePage({ params }) {
  const { type: key } = await params;
  return projectPage(params, "content types", { list: "/types" }, ({ list, ...data }) => {
    const type = list.types.find((type) => type.key === key);
    if (!type) notFound();
    return <ContentType key={type.id} {...data} type={type} types={list.types} />;
  });
}
