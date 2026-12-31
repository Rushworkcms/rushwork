import { redirect } from "next/navigation";

import { Review } from "@/components/content/builder/review";
import { Refused } from "@/lib/project-page";
import { typePage } from "@/lib/type-page";
import { typePath } from "@/lib/types";

export const metadata = { title: "Review changes" };

export default function ReviewPage({ params }) {
  return typePage(params, {}, (data) => {
    if (!data.project.permissions.includes("types.manage")) return <Refused reason="permission_denied" />;
    if (data.project.state === "archived") return <Refused reason="project_archived" />;
    // Without a draft there is nothing to review: it was published or discarded.
    if (!data.draft) redirect(typePath(data.base, data.type));
    return <Review {...data} />;
  });
}
