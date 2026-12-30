import { News, PageHeader, Section } from "@/components/layout/page";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Status } from "@/components/ui/status";
import { perMinute as number } from "@/lib/key-limits";
import { sizeText } from "@/lib/media";

const COLUMNS = [
  { name: "What", width: "w-[34%] @max-3xl:w-auto" },
  { name: "Used", width: "w-[22%] @max-3xl:w-auto" },
  { name: "Limit", width: "w-[18%]", wide: true },
  { name: "Share of the limit", quiet: true, width: "w-[26%]", wide: true },
];

function Share({ name, used, most, words, reached }) {
  return (
    <svg
      role="img"
      aria-label={`${name}: ${words}`}
      className="block h-1.5 w-full rounded-md bg-subtle in-[tr:hover]:bg-selected"
    >
      {/* An attribute, because the page allows no inline styles. */}
      <rect
        width={`${Math.min(used / most, 1) * 100}%`}
        height="100%"
        rx="3"
        className={reached ? "fill-warning" : "fill-control"}
      />
    </svg>
  );
}

/** `full` is for the things that a project gets no more of. Requests are refused for a moment, and work only waits. */
function rowsOf({ websites, keys, storage, requests, jobs }) {
  return [
    {
      name: "Storage",
      about: "Files and the smaller copies of pictures",
      ...storage,
      write: sizeText,
      full: (used, most) =>
        `This project uses ${used} of ${most}. All files stay. To upload more, delete some first, or ask the person who runs this server for more.`,
    },
    {
      name: "Websites",
      about: "Verified or not",
      ...websites,
      full: (used, most) =>
        `This project has ${used} of ${most} websites. All of them keep working. To add another one, remove one first, or ask the person who runs this server for more.`,
    },
    {
      name: "API keys",
      about: "Working keys",
      ...keys,
      full: (used, most) =>
        `This project has ${used} of ${most} working API keys. All of them keep working. To create another one, revoke one first, or ask the person who runs this server for more.`,
    },
    {
      name: "Requests in one minute",
      about: "The busiest minute of the last 30 days",
      used: requests.busiest_minute,
      most: requests.most,
      shown: requests.busiest_minute ? `About ${number(requests.busiest_minute)}` : "None",
    },
    { name: "Work at the same time", about: "Checks, messages and releases", ...jobs, waits: true },
  ].map((row) => {
    const { used, most, waits, write = number } = row;
    const limit = most === null ? null : write(most);
    return { ...row, shown: row.shown ?? write(used), limit, reached: Boolean(limit) && !waits && used >= most };
  });
}

export function Usage({ project, usage }) {
  const rows = rowsOf(usage);
  // In an archived project nothing can be added or removed, so no advice.
  const full = project.state === "active" ? rows.filter((row) => row.full && row.reached) : [];
  return (
    <>
      {full.map(({ name, full, shown, limit }) => (
        <News key={name} news={{ tone: "warning", text: full(shown, limit) }} />
      ))}
      <PageHeader title="Usage" description={`What ${project.name} uses of this server.`} />
      <Section>
        <DataTable
          label="Usage and limits"
          columns={COLUMNS}
          rows={rows.map((row) => {
            const { name, about, used, most, shown, limit, reached } = row;
            return {
              id: name,
              cells: [
                <span key="name" className="block">
                  <span className="block font-medium">{name}</span>
                  <span className="block text-sm text-muted">{about}</span>
                </span>,
                <span key="used">
                  {reached ? <Status tone="warning">{shown}</Status> : shown}
                  <NarrowOnly>{limit ? `Limit ${limit}` : "No limit"}</NarrowOnly>
                </span>,
                limit ?? "No limit",
                limit && (
                  <Share
                    key="share"
                    name={name}
                    used={used}
                    most={most}
                    reached={reached}
                    words={`${shown} of ${limit}`}
                  />
                ),
              ],
            };
          })}
        />
        <p className="max-w-edge-600 px-edge py-5 text-muted">
          Requests are counted every 30 seconds, so that number is approximate. The person who runs this server sets the
          limits.
        </p>
      </Section>
    </>
  );
}
