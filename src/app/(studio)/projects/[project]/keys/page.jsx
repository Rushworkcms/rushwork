import { KeyList } from "@/components/project/lists";

export const metadata = { title: "API keys" };

export default function KeysPage({ params }) {
  return <KeyList params={params} />;
}
