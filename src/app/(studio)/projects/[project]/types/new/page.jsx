import { NewType } from "@/components/content/content-types";
import { addingPage } from "@/lib/project-page";

export const metadata = { title: "Create a content type" };

export default function NewTypePage({ params }) {
  return addingPage(params, "content types", "types.manage", { list: "/types" }, ({ base, list }) => (
    <NewType base={base} types={list.types} />
  ));
}
