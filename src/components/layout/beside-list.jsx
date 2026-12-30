import "server-only";

import { Beside } from "@/components/layout/beside";
import { readLayout } from "@/lib/layout";

/** Puts `list` beside the details for people who chose the wide layout. For everyone else the list is not even read. */
export async function BesideList({ list, children }) {
  return (await readLayout()) === "wide" ? <Beside list={list}>{children}</Beside> : children;
}
