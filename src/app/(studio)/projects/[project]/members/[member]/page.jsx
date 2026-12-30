import { BesideList } from "@/components/layout/beside-list";
import { MemberList } from "@/components/project/lists";
import { Member } from "@/components/project/member";
import { readSession } from "@/lib/api-server";
import { projectPage, segment } from "@/lib/project-page";

export const metadata = { title: "Member" };

export default async function MemberPage({ params }) {
  const { person } = await readSession();
  const reads = {
    member: ({ member }) => `/members/${segment(member)}`,
    held: ({ member }) => `/members/${segment(member)}/permissions`,
    list: "/roles",
  };
  return projectPage(params, "members", reads, ({ project, base, member, held, list }) => (
    <BesideList list={<MemberList params={params} open={member.id} />}>
      {/* A new role starts the form over. */}
      <Member
        key={member.role_id}
        project={project}
        base={base}
        me={person.id}
        member={member}
        permissions={held.permissions}
        roles={list.roles}
      />
    </BesideList>
  ));
}
