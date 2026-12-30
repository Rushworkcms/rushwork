import { PageHeader, Tabs } from "@/components/layout/page";

/** The parts of the API page. `current` is "api", "keys" or "explorer". Only parts that the person may open are listed. */
export function ApiHeader({ project, base, current, children }) {
  const may = (permission) => project.permissions.includes(permission);
  return (
    <>
      <PageHeader title="API" description={`How websites and programs read the content of ${project.name}.`}>
        {children}
      </PageHeader>
      <Tabs
        label="API"
        current={`${base}/${current}`}
        tabs={[
          [`${base}/api`, "Settings"],
          ...(may("keys.read") ? [[`${base}/keys`, "Keys"]] : []),
          ...(may("content.read") ? [[`${base}/explorer`, "Explorer"]] : []),
        ]}
      />
    </>
  );
}
