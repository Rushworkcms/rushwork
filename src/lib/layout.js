import "server-only";

import { cookies } from "next/headers";

/** "wide" or "centered", as each person chose it in the account menu. */
export const readLayout = async () =>
  (await cookies()).get("rushwork_layout")?.value === "centered" ? "centered" : "wide";
