import Link from "next/link";

import { State } from "@/components/layout/state";
import { Button } from "@/components/ui/button";

export const metadata = { title: "Page not found" };

export default function NotFound() {
  return (
    <State title="Page not found" text="The address may be wrong, or the page was moved. The search above finds it.">
      <Button asChild variant="primary">
        <Link href="/docs">Go to the documentation</Link>
      </Button>
    </State>
  );
}
