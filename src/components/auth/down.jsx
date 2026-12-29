"use client";

import { useRouter } from "next/navigation";

import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Button } from "@/components/ui/button";

const SITE = { name: "Rushwork", sentence: "Structured content for your websites and apps.", layout: "split" };

export function Down({ requestId }) {
  const router = useRouter();
  return (
    <SignedOut site={SITE} stop={1}>
      <Title text="The server or its database does not answer, so nobody can sign in. Your content is not affected.">
        Rushwork is not available
      </Title>
      <Button variant="primary" onClick={() => router.refresh()}>
        Try again
      </Button>
      <p className="text-sm text-muted">
        {requestId ? (
          <>
            For the administrator: request <span className="break-all">{requestId}</span>
          </>
        ) : (
          "For the administrator: the Studio cannot reach the address in RUSHWORK_API_URL."
        )}
      </p>
    </SignedOut>
  );
}
