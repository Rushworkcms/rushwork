import { TypeSettings } from "@/components/content/builder/type-settings";
import { typePage } from "@/lib/type-page";

export const metadata = { title: "Settings of a content type" };

export default function TypeSettingsPage({ params }) {
  return typePage(params, { uses: "/uses" }, (data) => <TypeSettings {...data} />);
}
