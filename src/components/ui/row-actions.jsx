import Link from "next/link";

import { Button } from "@/components/ui/button";

/** The control at the end of a table row. */
export const RowAction = (props) => (
  <span className="flex justify-end">
    <Button size="compact" {...props} />
  </span>
);

export const RowLink = ({ href, label, className, children }) => (
  <RowAction asChild className={className}>
    <Link href={href} aria-label={label}>
      {children}
    </Link>
  </RowAction>
);

/** Opens the details of a row. While they stand beside the list, it closes them. */
export const RowOpen = ({ list, id, name, open }) => (
  <RowLink
    href={open ? list : `${list}/${id}`}
    label={`${open ? "Close" : "Open"} ${name}`}
    // The open row has the color that a button normally has.
    className={open ? "bg-selected" : undefined}
  >
    {open ? "Close" : "Open"}
  </RowLink>
);

/** The name of a row, which also leads to its page. `link` are more attributes of that link. */
export function RowName({ href, open, link, initial, name, under, mono, children }) {
  const text = "block font-medium wrap-anywhere";
  return (
    <div className="flex items-center gap-3">
      {initial && (
        <span
          aria-hidden="true"
          className="grid size-7 shrink-0 place-items-center rounded-md bg-selected text-sm font-medium"
        >
          {[...name][0]}
        </span>
      )}
      <div className="min-w-0">
        {href ? (
          <Link
            href={href}
            {...link}
            aria-current={open ? "page" : undefined}
            className={`${text} rounded-md hover:underline hover:underline-offset-[3px]`}
          >
            {name}
          </Link>
        ) : (
          <span className={text}>{name}</span>
        )}
        {under && <span className={`block text-sm wrap-anywhere text-muted ${mono ? "font-mono" : ""}`}>{under}</span>}
        {children}
      </div>
    </div>
  );
}
