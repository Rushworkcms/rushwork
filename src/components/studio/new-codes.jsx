"use client";

import { useState } from "react";
import Link from "next/link";

import { BackLink, PageHeader, Section } from "@/components/layout/page";
import { ShowCodes } from "@/components/studio/show-codes";
import { Button } from "@/components/ui/button";
import { Form, SubmitButton } from "@/components/ui/form";
import { confirmPath } from "@/lib/confirm";

export function NewCodes({ left }) {
  const [codes, setCodes] = useState(null);
  if (codes) return <ShowCodes codes={codes} />;
  return (
    <>
      <BackLink href="/account/security">All security settings</BackLink>
      <PageHeader
        title="Make new recovery codes"
        description={
          left
            ? `You get 10 new ones. The ${left === 1 ? "one you have left stops" : `${left} you have left stop`} working at once.`
            : "You get 10 new ones. You have none left now."
        }
      />
      <Section>
        <div className="px-4 pt-5 pb-6 md:px-8 md:pt-6 md:pb-7">
          <Form
            path="/auth/mfa/recovery-codes/regenerate"
            tooMany="new codes today"
            explain={(error) => {
              if (error.code === "step_up_required") window.location.replace(confirmPath("codes"));
            }}
            onDone={(data) => setCodes(data.recovery_codes)}
          >
            <div className="flex flex-wrap gap-3">
              <SubmitButton working="Making codes...">Make 10 new codes</SubmitButton>
              <Button asChild>
                <Link href="/account/security">Keep the old ones</Link>
              </Button>
            </div>
          </Form>
        </div>
      </Section>
    </>
  );
}
