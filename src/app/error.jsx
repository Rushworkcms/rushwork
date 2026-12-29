"use client";

import { Message } from "@/components/layout/message";
import { Button } from "@/components/ui/button";

export default function ErrorPage({ reset }) {
  return (
    <Message title="This page could not be shown" text="Something went wrong on our side. Trying again often helps.">
      <Button variant="primary" onClick={reset}>
        Try again
      </Button>
    </Message>
  );
}
