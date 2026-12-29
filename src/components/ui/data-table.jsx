import { cn } from "@/lib/cn";

const EDGE = "first:pl-4 last:pr-4 md:first:pl-8 md:last:pr-8";
// Counted from the space of the table, not of the window, because the sidebar can be wide or narrow.
const WIDE_ONLY = "@max-3xl:hidden";

/**
 * Row lines run from edge to edge. `columns` are `{ name, width, wide }`. Columns with `wide` show only when there is room,
 * so the first cell repeats what matters of them in a `NarrowOnly`.
 * `rows` are `{ id, cells, below }`. `below` opens under its row, for a question about it.
 */
export function DataTable({ label, columns, rows }) {
  return (
    <div className="@container">
      <table aria-label={label} className="w-full border-collapse text-left">
        <thead>
          <tr>
            {columns.map(({ name, width, wide, quiet }) => (
              <th
                key={name}
                scope="col"
                className={cn("h-9 border-b px-3 text-sm font-normal text-muted", EDGE, width, wide && WIDE_ONLY)}
              >
                {quiet ? <span className="sr-only">{name}</span> : name}
              </th>
            ))}
          </tr>
        </thead>
        {rows.map(({ id, cells, below }) => (
          <tbody key={id} className="border-b">
            <tr className="hover:bg-subtle">
              {cells.map((cell, index) => {
                const Cell = index ? "td" : "th";
                return (
                  <Cell
                    key={columns[index].name}
                    scope={index ? undefined : "row"}
                    className={cn("h-[52px] px-3 py-2 font-normal", EDGE, columns[index].wide && WIDE_ONLY)}
                  >
                    {cell}
                  </Cell>
                );
              })}
            </tr>
            {below && (
              <tr>
                <td colSpan={columns.length} className="border-t px-4 py-4 md:px-8">
                  {below}
                </td>
              </tr>
            )}
          </tbody>
        ))}
      </table>
    </div>
  );
}

export function NarrowOnly({ children }) {
  return <span className="block text-sm wrap-anywhere text-muted @3xl:hidden">{children}</span>;
}
