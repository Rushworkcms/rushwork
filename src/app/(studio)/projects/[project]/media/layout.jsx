import { cookies } from "next/headers";

import { MediaSpace } from "@/components/content/media-space";
import { projectPage } from "@/lib/project-page";

/** The folders stay while a person goes from one to the next, and so do uploads and what is chosen. */
export default async function MediaLayout({ params, children }) {
  const view = (await cookies()).get("rushwork_media")?.value === "list" ? "list" : "grid";
  return projectPage(params, "media", { tree: "/media/folders" }, (data) => (
    <MediaSpace {...data} view={view}>
      {children}
    </MediaSpace>
  ));
}
