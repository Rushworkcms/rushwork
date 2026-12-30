import Link from "next/link";
import { PageHeader, Section } from "@/components/layout/page";
import { eventLook } from "@/components/project/events";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { When } from "@/components/ui/when";

const COLUMNS = [
  { name: "What happened", width: "w-[44%] @max-3xl:w-auto" },
  { name: "Who", wide: true },
  { name: "Device", wide: true },
  { name: "When" },
];

export function ProjectActivity({ base, events, more, later }) {
  return (
    <>
      <PageHeader
        title="Activity"
        description="Changes to this project and refused tries. Nobody can edit this list."
      />
      <Section>
        {events.length ? (
          <DataTable
            label="Activity"
            columns={COLUMNS}
            rows={events.map(({ id, at, action, who, device }) => {
              const [Icon, words, color] = eventLook(action);
              const name = who ?? "Rushwork";
              return {
                id,
                cells: [
                  <div key="what" className="flex items-start gap-2.5">
                    <Icon size={16} className={`mt-[3px] shrink-0 ${color}`} aria-hidden="true" />
                    <span>
                      <span className="block font-medium">{words}</span>
                      <NarrowOnly>
                        {name}
                        {who && `, ${device}`}
                      </NarrowOnly>
                    </span>
                  </div>,
                  <span key="who" className="wrap-anywhere">
                    {name}
                  </span>,
                  who ? device : "",
                  <span key="when" className="text-muted">
                    <When at={at} />
                  </span>,
                ],
              };
            })}
          />
        ) : (
          <p className="px-edge py-6 text-muted">There is nothing older than this.</p>
        )}
      </Section>
      {(more || later) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
          {later && (
            <Button asChild>
              <Link href={`${base}/activity`}>Newest</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={`${base}/activity?before=${events.at(-1).id}`}>Older</Link>
            </Button>
          )}
        </nav>
      )}
    </>
  );
}
