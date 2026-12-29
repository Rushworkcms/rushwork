import { notFound } from "next/navigation";

import { Down } from "@/components/auth/down";
import { SetupFlow } from "@/components/auth/setup-flow";
import { readSite } from "@/lib/api-server";

export const metadata = { title: "First setup" };

export default async function SetupPage() {
  const { site, down, requestId } = await readSite();
  if (down) return <Down requestId={requestId} />;
  if (site.set_up) notFound();
  return <SetupFlow site={site} />;
}
