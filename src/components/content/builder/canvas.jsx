"use client";

import { DotsSixVerticalIcon } from "@phosphor-icons/react";

import { KindIcon, Mark } from "@/components/content/builder/kinds";
import { Button } from "@/components/ui/button";
import { MoveButtons, useOrder } from "@/components/ui/order";
import { cn } from "@/lib/cn";
import { aboutField, markOf } from "@/lib/types";

const sayPlace = (name, place, count) => `${name} moved to place ${place} of ${count}.`;

function Heading({ children }) {
  return <h3 className="border-b px-(--row) pt-4 pb-2 text-xs text-muted">{children}</h3>;
}

/** Neighbours with the same section, in the real order of the fields. */
function inRuns(fields) {
  const runs = [];
  let named = false;
  fields.forEach((field, place) => {
    named ||= Boolean(field.settings.section);
    const section = field.settings.section || (named ? "Other fields" : null);
    if (!runs.length || runs.at(-1).section !== section) runs.push({ section, rows: [] });
    runs.at(-1).rows.push({ field, place });
  });
  return runs;
}

/**
 * The fields of a type as rows. `shown` are those of the form, also the ones that this draft retires, and `retired`
 * those that an earlier version did. `below` is what opens under the chosen row when there is no room beside the list.
 */
export function Canvas({ shown, retired, published, words, chosen, mayChange, below, onChoose, onMove, onRestore }) {
  const order = useOrder({ names: shown.map(({ name }) => name || "The field"), onMove, say: sayPlace });

  const about = (field) => (
    <>
      <span className="font-medium wrap-anywhere">{field.name || "No name yet"}</span>{" "}
      <span className="font-mono text-sm wrap-anywhere text-muted">{field.key}</span>
      <span className="block text-sm text-muted">{aboutField(field, words)}</span>
    </>
  );

  return (
    <div className="border-t">
      {inRuns(shown).map(({ section, rows }, index) => (
        <div key={rows[0].field.uid}>
          {section && <Heading>Section: {section}</Heading>}
          <ol aria-label={section ? `Fields in ${section}` : index ? "More fields" : "Fields"} {...order.list}>
            {rows.map(({ field, place }) => {
              const open = field.uid === chosen;
              const mark = markOf(field, published);
              const name = field.name || "the field";
              return (
                <li
                  key={field.uid}
                  data-field={field.uid}
                  {...order.row(place)}
                  className={cn("relative border-b", order.dragged === place && "bg-subtle")}
                >
                  {order.line(place)}
                  <div
                    className={cn(
                      "flex min-h-14 items-center gap-3 pr-2 pl-(--row) md:pr-4 @min-[760px]/builder:pr-6",
                      open && "bg-subtle",
                    )}
                  >
                    <KindIcon kind={field.shape.kind} />
                    <button
                      type="button"
                      aria-expanded={open}
                      onClick={() => onChoose(open ? null : field.uid)}
                      className="min-w-0 flex-1 rounded-md py-2 text-left"
                    >
                      {about(field)}
                      {field.retired && (
                        <span className="mt-1 block text-sm">
                          Editors stop seeing it when you publish. Its values are kept.
                        </span>
                      )}
                      <Mark mark={mark} className="mt-1 @min-[600px]/builder:hidden" />
                    </button>
                    <Mark mark={mark} className="shrink-0 @max-[599px]/builder:hidden" />
                    {mayChange && (
                      <span className={cn("flex shrink-0 items-center", open && "[&_button:hover]:bg-selected")}>
                        <MoveButtons name={name} place={place} count={shown.length} onMove={order.move} />
                        <span
                          {...order.handle(place)}
                          className="grid size-9 cursor-grab place-items-center text-muted hover:text-foreground max-md:hidden pointer-coarse:hidden"
                        >
                          <DotsSixVerticalIcon size={16} />
                        </span>
                      </span>
                    )}
                  </div>
                  {open && below && <div className="border-t px-(--row) pt-5 pb-7">{below}</div>}
                </li>
              );
            })}
          </ol>
        </div>
      ))}
      {retired.length > 0 && (
        <>
          <Heading>Retired. Hidden from editors and websites, values kept.</Heading>
          <ul aria-label="Retired fields">
            {retired.map((field) => (
              <li
                key={field.uid}
                data-field={field.uid}
                className="flex min-h-14 items-center gap-3 border-b pr-2 pl-(--row) md:pr-4"
              >
                <KindIcon kind={field.shape.kind} />
                <div className="min-w-0 flex-1 py-2">{about(field)}</div>
                {mayChange && (
                  <Button size="compact" aria-label={`Bring back ${field.name}`} onClick={() => onRestore(field.uid)}>
                    Bring back
                  </Button>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
      <p role="status" className="sr-only">
        {order.said}
      </p>
    </div>
  );
}
