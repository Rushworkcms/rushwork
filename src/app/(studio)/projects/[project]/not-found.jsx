import Link from "next/link";

import { State } from "@/components/layout/state";
import { Button } from "@/components/ui/button";

export default function ProjectNotFound() {
  return (
    <State
      title="There is nothing here"
      text="The address may have a typing mistake, it may be deleted, or you are not a member of the project. We show the same page in all three cases."
    >
      <Button asChild variant="primary">
        <Link href="/projects">Go to your projects</Link>
      </Button>
    </State>
  );
}
