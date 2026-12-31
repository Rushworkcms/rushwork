import { BackLink, PageHeader, Tabs } from "@/components/layout/page";
import { Note } from "@/components/ui/note";
import { typePath } from "@/lib/types";

/** The top of the four pages of one content type. `current` is "", "versions", "api" or "settings". */
export function TypeHeader({ base, type, current, description, status, children }) {
  const at = typePath(base, type);
  return (
    <>
      <BackLink href={`${base}/types`}>All content types</BackLink>
      <PageHeader
        title={type.name}
        description={
          <>
            <span className="font-mono text-sm">{type.key}</span> in the API. {description}
            {status && <span className="mt-1.5 block text-foreground">{status}</span>}
          </>
        }
      >
        {children && <div className="flex flex-wrap gap-3 max-md:w-full max-md:flex-col">{children}</div>}
      </PageHeader>
      <Tabs
        label="Content type"
        current={current ? `${at}/${current}` : at}
        tabs={[
          [at, "Fields"],
          [`${at}/versions`, "Versions"],
          [`${at}/api`, "API"],
          [`${at}/settings`, "Settings"],
        ]}
      />
    </>
  );
}

/** One line below the tabs that concerns the whole page, with what a person can do about it. */
export function Band({ tone, children, actions, ...props }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 border-t px-edge py-3.5" {...props}>
      <Note tone={tone} role={tone === "danger" ? "alert" : undefined}>
        {children}
      </Note>
      {actions && <div className="flex flex-wrap gap-3">{actions}</div>}
    </div>
  );
}
