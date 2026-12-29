"use client";

import { useTransition } from "react";
import { useRouter } from "next/navigation";
import { ArrowClockwiseIcon } from "@phosphor-icons/react";

import { Button } from "@/components/ui/button";
import { DotLoader } from "@/components/ui/dot-loader";

export function CheckAgain() {
  const router = useRouter();
  const [checking, start] = useTransition();
  return (
    <Button
      variant="primary"
      aria-disabled={checking}
      onClick={() => !checking && start(() => router.refresh())}
      className="min-w-[148px] max-md:w-full"
    >
      {checking ? <DotLoader /> : <ArrowClockwiseIcon size={16} aria-hidden="true" />}
      {checking ? "Checking..." : "Check again"}
    </Button>
  );
}
