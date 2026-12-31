import { Builder } from "@/components/content/builder/builder";
import { readLayout } from "@/lib/layout";
import { typePage } from "@/lib/type-page";

export const metadata = { title: "Content type" };

export default async function TypePage({ params, searchParams }) {
  const { field, tab } = await searchParams;
  const layout = await readLayout();
  return typePage(params, {}, (data) => (
    <Builder key={`${data.type.id} ${data.type.version}`} {...data} layout={layout} open={{ field, tab }} />
  ));
}
