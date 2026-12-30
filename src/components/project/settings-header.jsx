import { PageHeader, Tabs } from "@/components/layout/page";

/** `current` is the address of the open part. */
export function SettingsHeader({ base, current }) {
  return (
    <>
      <PageHeader title="Settings" description="What is true for the whole project, in every environment." />
      <Tabs
        label="Settings"
        current={current}
        tabs={[
          [`${base}/settings`, "General"],
          [`${base}/settings/website`, "Website"],
          [`${base}/settings/content`, "Content"],
        ]}
      />
    </>
  );
}
