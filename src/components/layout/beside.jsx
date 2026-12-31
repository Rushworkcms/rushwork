"use client";

import { createContext, useContext } from "react";

export const Side = createContext(null);

/** "list" or "details" inside of `Beside`, and nothing on a page of its own. */
export const useSide = () => useContext(Side);

/**
 * A list with the details of one row beside it. Below 1400px there is no room for both, so the details are the whole page.
 * CSS decides that, so the address and the parts are the same at every size.
 */
export function Beside({ list, children }) {
  return (
    <div className="flex flex-1 flex-col beside:grid beside:grid-cols-[minmax(0,1fr)_560px]">
      <div className="@container min-w-0 max-[1399.98px]:hidden">
        <Side value="list">{list}</Side>
      </div>
      <div className="@container flex min-w-0 flex-1 flex-col beside:border-l">
        <Side value="details">{children}</Side>
      </div>
    </div>
  );
}

const PAGE = "text-2xl leading-[1.2] font-semibold tracking-[-0.01em] wrap-anywhere";

/** The name of a page. Beside a list it is one level lower, because the list has the name of the page. */
export function PageTitle({ children }) {
  if (useSide() !== "details") return <h1 className={PAGE}>{children}</h1>;
  return (
    <>
      <h1 className={`${PAGE} beside:hidden`}>{children}</h1>
      <h2 className="hidden text-xl leading-[1.3] font-semibold wrap-anywhere beside:block">{children}</h2>
    </>
  );
}

/** Gone while the list itself stands beside it. */
export const AlonePart = ({ children }) => (
  <div className={useSide() === "details" ? "beside:hidden" : undefined}>{children}</div>
);
