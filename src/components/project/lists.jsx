import "server-only";

import { connection } from "next/server";

import { Keys } from "@/components/project/keys";
import { Members } from "@/components/project/members";
import { Websites } from "@/components/project/websites";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { projectPage, segment } from "@/lib/project-page";

// The lists that can stand beside the details of one row. `open` is the ID of that row.
// Websites and keys show the environment that is chosen in the header.

export const WebsiteList = ({ params, open }) =>
  projectPage(params, "websites", { list: "/websites" }, async ({ list, ...data }) => (
    <Websites {...data} {...list} environment={await chosenEnvironment(data.project.slug)} open={open} />
  ));

export async function KeyList({ params, open }) {
  await connection();
  const now = Date.now();
  return projectPage(params, "API keys", { list: "/keys" }, async ({ list, ...data }) => (
    <Keys {...data} {...list} environment={await chosenEnvironment(data.project.slug)} now={now} open={open} />
  ));
}

export function MemberList({ params, after, open }) {
  const path = `/members${after ? `?after=${segment(after)}` : ""}`;
  return projectPage(params, "members", { list: path }, ({ list, ...data }) => (
    <Members {...data} {...list} later={Boolean(after)} open={open} />
  ));
}
