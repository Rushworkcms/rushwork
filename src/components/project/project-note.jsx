import Link from "next/link";

import { Button } from "@/components/ui/button";
import { Note } from "@/components/ui/note";

/** Above every page of an archived project. */
export function ProjectNote({ owner, base }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 border-b px-edge py-3.5">
      <Note tone="archived">
        This project is archived. You can read everything in it and change nothing, and its API keys do not work.
        {!owner && " Only an owner can reopen it."}
      </Note>
      {owner && (
        <Button asChild size="compact">
          <Link href={`${base}/settings`}>Reopen in the settings</Link>
        </Button>
      )}
    </div>
  );
}
