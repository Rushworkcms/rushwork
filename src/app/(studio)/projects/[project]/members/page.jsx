import { MemberList } from "@/components/project/lists";

export const metadata = { title: "Members" };

export default async function MembersPage({ params, searchParams }) {
  const { after } = await searchParams;
  return <MemberList params={params} after={after} />;
}
