import { Activity } from "@/components/studio/activity";
import { readActivity } from "@/lib/api-server";

export const metadata = { title: "Security activity" };

const ID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

export default async function ActivityPage({ searchParams }) {
  const { before } = await searchParams;
  const start = ID.test(before ?? "") ? before : undefined;
  return <Activity {...await readActivity(start)} older={Boolean(start)} />;
}
