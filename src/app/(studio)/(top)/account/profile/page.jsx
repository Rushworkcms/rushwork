import { Profile } from "@/components/studio/profile";
import { readAccount, readSecurity } from "@/lib/api-server";
import { confirmPath, sensitivePath } from "@/lib/confirm";

export const metadata = { title: "Profile" };

export default async function ProfilePage({ searchParams }) {
  const [account, security, { open }] = await Promise.all([readAccount(), readSecurity(), searchParams]);
  const confirmFirst = sensitivePath("email", security) === confirmPath("email");
  return <Profile account={account} confirmFirst={confirmFirst} open={confirmFirst ? undefined : open} />;
}
