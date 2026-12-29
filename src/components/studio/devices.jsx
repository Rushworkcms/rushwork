"use client";

import { useRef, useState } from "react";
import { useRouter } from "next/navigation";
import { DeviceMobileIcon, LaptopIcon } from "@phosphor-icons/react";

import { PageHeader, Saved, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Note } from "@/components/ui/note";
import { Question } from "@/components/ui/question";
import { Status } from "@/components/ui/status";
import { When } from "@/components/ui/when";
import { send } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

const COLUMNS = [
  { name: "Device", width: "w-[34%] @max-3xl:w-auto" },
  { name: "Address", wide: true },
  { name: "Last active", wide: true },
  { name: "Signed in", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

const isPhone = (name) => /iPhone|iPad|Android/.test(name);

export function Devices({ devices }) {
  const router = useRouter();
  const [asking, setAsking] = useState(null);
  const [news, setNews] = useState(null);
  const opener = useRef(null);
  const others = devices.length - 1;

  function ask(id, event) {
    opener.current = event.currentTarget;
    setNews(null);
    setAsking(id);
  }

  function close() {
    setAsking(null);
    opener.current?.focus();
  }

  async function signOut(method, path, text) {
    const { error } = await send(method, path);
    // Signed out from somewhere else in the meantime is what was asked for, too.
    if (error?.code === "not_signed_in") return router.refresh();
    if (error && error.code !== "not_found") return generalProblem(error).text;
    setAsking(null);
    setNews(text);
    router.refresh();
  }

  const rows = devices.map((device) => ({
    id: device.id,
    cells: [
      <div key="name" className="flex items-center gap-3">
        <span className="shrink-0 text-muted">
          {isPhone(device.name) ? (
            <DeviceMobileIcon size={20} aria-hidden="true" />
          ) : (
            <LaptopIcon size={20} aria-hidden="true" />
          )}
        </span>
        <span className="min-w-0">
          <span className="block font-medium">{device.name}</span>
          <NarrowOnly>
            {device.address}, {device.current ? "active now" : <When inside at={device.last_seen_at} />}
          </NarrowOnly>
        </span>
      </div>,
      <span key="address" className="break-all tabular-nums">
        {device.address}
      </span>,
      device.current ? "Now" : <When key="seen" at={device.last_seen_at} />,
      <When key="since" at={device.signed_in_at} />,
      device.current ? (
        <span key="here" className="flex justify-end whitespace-nowrap">
          <Status tone="success">This one</Status>
        </span>
      ) : (
        <span key="action" className="flex justify-end">
          <Button
            variant="danger"
            size="compact"
            aria-label={`Sign out ${device.name}, ${device.address}`}
            aria-expanded={asking === device.id}
            onClick={(event) => ask(device.id, event)}
          >
            Sign out
          </Button>
        </span>
      ),
    ],
    below: asking === device.id && (
      <Question
        title={`Sign out ${device.name}?`}
        text="It has to sign in again before it can open your account."
        yes="Sign out device"
        working="Signing out..."
        onNo={close}
        onYes={() => signOut("DELETE", `/auth/sessions/${device.id}`, `${device.name} is signed out.`)}
      />
    ),
  }));

  return (
    <>
      <Saved>{news && <Note tone="success">{news}</Note>}</Saved>
      <PageHeader title="Devices" description="Where your account is signed in now." />
      <Section>
        <div className="flex flex-col gap-4 px-4 py-5 md:px-8 md:py-6">
          <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-4">
            <div className="max-w-[560px]">
              <h2 className="font-medium">
                {others ? `${devices.length} devices, this one included` : "Only this device"}
              </h2>
              <p className="text-muted">
                {others
                  ? "Something you do not recognize? Sign it out, then change your password."
                  : "Your account is not signed in anywhere else."}
              </p>
            </div>
            {others > 0 && (
              <Button variant="danger" aria-expanded={asking === "all"} onClick={(event) => ask("all", event)}>
                Sign out everywhere else
              </Button>
            )}
          </div>
          {asking === "all" && others > 0 && (
            <div className="border-t pt-4">
              <Question
                title={others === 1 ? "Sign out the other device?" : `Sign out ${others} other devices?`}
                text="Whoever uses them has to sign in again. This device stays signed in."
                yes="Sign out everywhere else"
                working="Signing out..."
                onNo={close}
                onYes={() => signOut("POST", "/auth/sessions/revoke-all", "Every other device is signed out.")}
              />
            </div>
          )}
        </div>
      </Section>
      <Section>
        <DataTable label="Signed-in devices" columns={COLUMNS} rows={rows} />
      </Section>
    </>
  );
}
