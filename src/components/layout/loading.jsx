"use client";

import { usePathname } from "next/navigation";

import { PageHeader, Section } from "@/components/layout/page";
import { DataTable } from "@/components/ui/data-table";

// The lists, by the end of their address: title, what is loading, and the columns that the page will have.
const LISTS = {
  projects: [
    "Projects",
    "your projects",
    ["Project", "Main website", "Environment", "Members", "State", "Last activity"],
  ],
  "installation/projects": ["Projects on this server", "the projects", ["Project", "Status", "Owners", "Members"]],
  "account/activity": ["Security activity", "the activity", ["What happened", "Device", "Address", "When"]],
  "account/devices": ["Devices", "your devices", ["Device", "Address", "Last used"]],
  content: ["Content", "the content", ["Title", "State", "Type", "Languages", "Changed"]],
  plans: ["Planned", "the plans", ["Entry", "What", "Where", "When"]],
  types: [
    "Content types",
    "the content types",
    ["Name", "Kind", "Fields", "Entries", "Development uses", "State", "Changed"],
  ],
  languages: ["Languages", "the languages", ["Language", "Entries", "Role"]],
  websites: ["Websites", "the websites", ["Website", "Ownership", "Connection", "Last check"]],
  environments: ["Environments", "the environments", ["Environment", "Published", "Websites", "API keys"]],
  releases: ["Releases", "the releases", ["Release", "From and to", "State", "Started"]],
  keys: ["API", "the keys", ["Key", "Kind", "Requests a minute", "Last used", "Ends"]],
  webhooks: ["Webhooks", "the webhooks", ["Webhook", "State", "Last delivered"]],
  apps: ["Apps", "the apps", ["App", "Permissions", "Last used"]],
  members: ["Members", "the members", ["Person", "Role", "Two-step codes", "Joined", "Last activity"]],
  invitations: ["Invitations", "the invitations", ["Email", "Role", "Invited by", "Works until"]],
  roles: ["Roles", "the roles", ["Role", "People", "Permissions"]],
  activity: ["Activity", "the activity", ["What happened", "Who", "Device", "When"]],
};
const WIDTHS = ["w-3/5", "w-4/5", "w-1/2", "w-2/3"];

const Bar = ({ width }) => <span className={`block h-3 max-w-full rounded-md bg-subtle ${width}`} />;

/** The rows of the builder. Their number and the name of the type are not known yet. */
const FieldsLoading = () => (
  <div className="animate-late">
    <div className="flex flex-col gap-3 px-edge pt-14 pb-7">
      <span className="block h-6 w-40 max-w-full rounded-md bg-subtle" />
      <p role="status" className="text-muted">
        Loading the fields.
      </p>
    </div>
    <ul aria-hidden="true" className="divide-y border-y">
      {[0, 1, 2, 3, 4].map((row) => (
        <li key={row} className="flex min-h-14 items-center gap-3 px-edge">
          <span className="size-4 shrink-0 rounded-md bg-subtle" />
          <span className="flex w-64 max-w-full flex-col gap-2">
            <Bar width={["w-24", "w-20", "w-32"][row % 3]} />
            <Bar width={WIDTHS[row % WIDTHS.length]} />
          </span>
        </li>
      ))}
    </ul>
  </div>
);

/** The folders at the left and the pictures beside them. */
const LoadingFiles = () => (
  <div className="flex-1 animate-late in-data-[layout=centered]:mx-auto in-data-[layout=centered]:w-full in-data-[layout=centered]:max-w-[1440px] lg:grid lg:grid-cols-[240px_minmax(0,1fr)]">
    <div aria-hidden="true" className="flex flex-col gap-5 px-5 py-7 max-lg:hidden">
      {[0, 1, 2, 3, 4, 5].map((row) => (
        <Bar key={row} width={WIDTHS[row % WIDTHS.length]} />
      ))}
    </div>
    <div className="px-4 pt-6 md:px-7 lg:border-l">
      <span aria-hidden="true" className="block h-6 w-40 rounded-md bg-subtle" />
      <div aria-hidden="true" className="grid grid-cols-2 gap-x-6 gap-y-8 pt-20 md:grid-cols-4">
        {[0, 1, 2, 3, 4, 5, 6, 7].map((tile) => (
          <span key={tile} className="block aspect-4/3 rounded-md bg-subtle" />
        ))}
      </div>
      <p role="status" className="py-4 text-sm text-muted">
        Loading the files
      </p>
    </div>
  </div>
);

/** Stands where the page will be, so nothing moves when it arrives. Still bars, and only after a moment, so quick pages never show them. */
export function Loading() {
  const path = usePathname().slice(1);
  if (/^projects\/[^/]+\/media(\/|$)/.test(path)) return <LoadingFiles />;
  const list = LISTS[path] ?? LISTS[/^projects\/[^/]+\/([a-z]+)$/.exec(path)?.[1]];
  if (/^projects\/[^/]+\/types\/(?!new$)[^/]+$/.test(path)) return <FieldsLoading />;
  if (!list) {
    return (
      <div className="animate-late">
        <div className="flex flex-col gap-3 px-edge pt-8 pb-7">
          <span className="block h-6 w-56 max-w-full rounded-md bg-subtle" />
          <Bar width="w-80" />
        </div>
        {[0, 1].map((group) => (
          <Section key={group}>
            <div className="grid gap-x-12 gap-y-5 px-edge py-6 @3xl:grid-cols-[240px_minmax(0,1fr)]">
              <Bar width="w-32" />
              <div className="flex max-w-[480px] flex-col gap-4">
                <Bar width="w-3/5" />
                <Bar width="w-full" />
                <Bar width="w-2/3" />
              </div>
            </div>
          </Section>
        ))}
        <Section>
          <p role="status" className="px-edge py-4 text-sm text-muted">
            Loading the page
          </p>
        </Section>
      </div>
    );
  }
  const [title, what, names] = list;
  const columns = names.map((name, index) => ({ name, wide: index > 0 }));
  const rows = [0, 1, 2, 3].map((row) => ({
    id: row,
    cells: names.map((name, index) => <Bar key={name} width={WIDTHS[(row + index) % WIDTHS.length]} />),
  }));
  return (
    <>
      <PageHeader title={title} />
      <Section>
        <div className="animate-late">
          <div aria-hidden="true">
            <DataTable label={title} columns={columns} rows={rows} />
          </div>
          <p role="status" className="px-edge py-4 text-sm text-muted">
            Loading {what}
          </p>
        </div>
      </Section>
    </>
  );
}
