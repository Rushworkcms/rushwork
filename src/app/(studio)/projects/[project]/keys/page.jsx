import { connection } from "next/server";

import { Keys } from "@/components/project/keys";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "API keys" };

export default async function KeysPage({ params }) {
  await connection();
  const now = Date.now();
  return projectPage(params, "API keys", { list: "/keys" }, ({ list, ...data }) => (
    <Keys {...data} {...list} now={now} />
  ));
}
