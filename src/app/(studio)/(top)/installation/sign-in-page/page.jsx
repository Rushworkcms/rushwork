import { notFound } from "next/navigation";

import { SignInPageEditor } from "@/components/installation/sign-in-page";
import { readSession, readSite } from "@/lib/api-server";

export const metadata = { title: "Sign-in page" };

export default async function SignInPageSettings() {
  const [{ person }, { site }] = await Promise.all([readSession(), readSite()]);
  // Everyone may see these words. Only the server decides who may change them.
  if (!person?.installation_owner) notFound();
  return <SignInPageEditor site={site} />;
}
