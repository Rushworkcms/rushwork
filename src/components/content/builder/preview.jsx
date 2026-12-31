"use client";

import { useState } from "react";

import { Editing, Fields } from "@/components/content/fields";
import { writeAt } from "@/lib/document";
import { startValues } from "@/lib/types";

const nothing = () => {};

/** The form that an editor would see. What is typed stays on this page and is sent nowhere. */
export function Preview({ base, type, types }) {
  const [document, setDocument] = useState(() => startValues(type));
  const editing = {
    base,
    types,
    problems: [],
    disabled: false,
    mayUpload: false,
    trying: true,
    change: (path, value) => setDocument((before) => writeAt(before, path, value)),
    enter: nothing,
    opened: null,
    setOpened: nothing,
  };
  return (
    <div className="flex max-w-[calc(680px+2*var(--row))] flex-col gap-6 px-(--row) pt-1 pb-7">
      <p className="text-muted">What an editor will see. Nothing you type here is saved.</p>
      <Editing value={editing}>
        <Fields type={type} path={[]} value={document} nested />
      </Editing>
    </div>
  );
}
