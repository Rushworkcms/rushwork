import Link from "next/link";

import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";

export function Expired({
  text = "It was already used, or its time ran out. Request a new one and use the newest message.",
  href,
  children,
}) {
  return (
    <>
      <Title arrived text={text}>
        This link no longer works
      </Title>
      <Button asChild variant="primary">
        <Link href={href}>{children}</Link>
      </Button>
    </>
  );
}
