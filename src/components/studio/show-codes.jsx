"use client";

import { useEffect, useRef } from "react";
import { useRouter } from "next/navigation";

import { RecoveryCodes, SAVE_CODES } from "@/components/auth/recovery-codes";
import { PageHeader, Section } from "@/components/layout/page";

/** New recovery codes, the only time they can be read. There is no back link, so nobody leaves by accident. */
export function ShowCodes({ codes }) {
  const router = useRouter();
  const top = useRef(null);
  useEffect(() => top.current?.focus(), []);
  return (
    <div ref={top} tabIndex={-1} className="outline-none">
      <PageHeader title={SAVE_CODES.title} description={SAVE_CODES.text} />
      <Section>
        <div className="px-4 pt-5 pb-6 md:px-8 md:pt-6 md:pb-7">
          <RecoveryCodes codes={codes} wide onSaved={() => router.push("/account/security")} />
        </div>
      </Section>
    </div>
  );
}
