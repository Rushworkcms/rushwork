import { cn } from "@/lib/cn";

const EDGE = "first:pl-edge last:pr-edge";
// Counted from the space of the table, not of the window, because the sidebar can be wide or narrow.
const WIDE_ONLY = "@max-3xl:hidden";

/**
 * Row lines run from edge to edge. `columns` are `{ name, width, wide }`. Columns with `wide` show only when there is room,
 * so the first cell repeats what matters of them in a `NarrowOnly`.
 * `rows` are `{ id, cells, below, open, chosen, props }`. `below` opens under its row, for a question about it. `open` marks the row whose details stand beside the list,
 * and `chosen` one whose box is filled. `props` go on the row itself.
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
        {rows.map(({ id, cells, below, open, chosen, props }) => (
          <tbody key={id} className="border-b">
            <tr
              {...props}
              className={cn("hover:bg-subtle", open && "bg-subtle", chosen && "bg-selected hover:bg-selected")}
            >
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
                <td colSpan={columns.length} className="border-t px-edge py-4">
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
