import Link from "next/link";

import { Message } from "@/components/layout/message";
import { Button } from "@/components/ui/button";

export const metadata = { title: "Page not found" };

export default function NotFound() {
  return (
    <Message title="Page not found" text="The address may be wrong, or the page was moved.">
      <Button asChild variant="primary">
        <Link href="/">Go to the start page</Link>
      </Button>
    </Message>
  );
}
