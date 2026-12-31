"use client";

import { useRef, useState } from "react";

import { Editing, Fields } from "@/components/content/fields";
import { Button } from "@/components/ui/button";
import { readAt, trail, writeAt } from "@/lib/document";
import { startValues } from "@/lib/types";

/** The form that an editor would see. What is typed stays on this page and is sent nowhere. */
export function Preview({ base, type, types }) {
  const [document, setDocument] = useState(() => startValues(type));
  const [opened, setOpened] = useState(null);
  const [place, setPlace] = useState([]);
  const box = useRef(null);
  // As in an entry, a part inside of another one takes over the column.
  const steps = trail(types, type, document, place);
  const above = steps.at(-2);

  function enter(path) {
    setPlace(path);
    requestAnimationFrame(() => box.current?.focus());
  }
  const editing = {
    base,
    types,
    problems: [],
    disabled: false,
    mayUpload: false,
    trying: true,
    change: (path, value) => setDocument((before) => writeAt(before, path, value)),
    enter,
    opened,
    setOpened,
  };
  return (
    <div
      ref={box}
      tabIndex={-1}
      className="flex max-w-[calc(680px+2*var(--row))] flex-col gap-6 px-(--row) pt-1 pb-7 outline-none"
    >
      <p className="text-muted">What an editor will see. Nothing you type here is saved.</p>
      {steps.length > 0 && (
        <div className="flex flex-col items-start gap-3">
          <Button size="compact" onClick={() => enter(above?.path ?? [])}>
            Back to {above?.name ?? "the whole form"}
          </Button>
          <h3 className="text-lg leading-[1.4] font-medium wrap-anywhere">{steps.at(-1).name}</h3>
        </div>
      )}
      <Editing value={editing}>
        <Fields
          key={place.join("/")}
          type={steps.at(-1)?.type ?? type}
          path={place}
          value={place.length ? readAt(document, place) : document}
          nested={place.length > 0}
        />
      </Editing>
    </div>
  );
}
