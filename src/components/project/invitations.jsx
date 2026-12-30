"use client";

import { useState } from "react";

import { News, PageHeader, Section } from "@/components/layout/page";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { RowAction } from "@/components/ui/row-actions";
import { Select } from "@/components/ui/select";
import { Day } from "@/components/ui/when";
import { confirmAt } from "@/lib/confirm";
import { useQuestions } from "@/lib/questions";

const COLUMNS = [
  { name: "Email", width: "w-[36%] @max-3xl:w-auto" },
  { name: "Role", wide: true },
  { name: "Invited by", wide: true },
  { name: "Works until", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function Invitations({ project, base, invitations, roles }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions();
  const [sent, setSent] = useState(0);
  // Nobody becomes an owner by an email link.
  const given = roles.filter((role) => role.yours_to_give && !role.owner);
  const archived = project.state === "archived";

  return (
    <>
      <News news={news} />
      <PageHeader
        title="Invitations"
        description="Invite someone by email. The link works once, for 7 days, and only for that address."
      />
      {!archived && (
        <Section>
          <div className="px-edge py-5 md:py-6">
            <Form
              // A new form after each invitation, so the next address starts empty.
              key={sent}
              path={`${base}/invitations`}
              tooMany="invitations"
              words={{ role_id: { unknown: ["This role was removed. Reload the page.", "Choose another role"] } }}
              explain={(error) => {
                if (error.code === "step_up_required") return window.location.assign(confirmAt(`${base}/invitations`));
                if (error.code === "already_member") {
                  return {
                    name: "email",
                    text: "This person is already in the project.",
                    short: "Enter another address",
                  };
                }
                if (error.code === "permission_denied") {
                  return "You cannot give this role, because it holds more than your own.";
                }
              }}
              onDone={(_, { email }) => {
                setNews(`We are sending an invitation to ${email}. It works for 7 days.`);
                setSent(sent + 1);
                router.refresh();
              }}
            >
              <div className="grid items-start gap-4 md:grid-cols-[minmax(0,2fr)_minmax(0,1fr)_auto]">
                <FormField as={Field} label="Email" name="email" type="email" />
                <Select
                  label="Role"
                  name="role_id"
                  defaultValue={given.find(({ name }) => name === "Editor")?.id}
                  options={given.map((role) => [role.id, role.name])}
                />
                <SubmitButton working="Sending..." className="md:mt-[29px]">
                  Send invitation
                </SubmitButton>
              </div>
              <p className="max-w-[720px] text-sm text-muted">
                You see the roles that hold no more than your own. Someone can become an owner later, on their page
                under Members.
              </p>
            </Form>
          </div>
        </Section>
      )}
      <Section>
        {invitations.length ? (
          <DataTable
            label="Waiting invitations"
            columns={COLUMNS}
            rows={invitations.map(({ id, email, role, invited_by, expires_at }) => ({
              id,
              cells: [
                <div key="email">
                  <span className="block font-medium wrap-anywhere">{email}</span>
                  <NarrowOnly>
                    {role}, until <Day at={expires_at} />
                  </NarrowOnly>
                </div>,
                role,
                invited_by,
                <Day key="until" at={expires_at} />,
                !archived && (
                  <RowAction
                    key="cancel"
                    variant="danger"
                    aria-label={`Cancel the invitation for ${email}`}
                    aria-expanded={asking === id}
                    onClick={(event) => ask(id, event)}
                  >
                    Cancel
                  </RowAction>
                ),
              ],
              below: asking === id && (
                <Question
                  title={`Cancel the invitation for ${email}?`}
                  text="Its link stops working at once."
                  yes="Cancel invitation"
                  no="Keep it"
                  working="Cancelling..."
                  onNo={close}
                  onYes={() =>
                    act("DELETE", `${base}/invitations/${id}`, {
                      done: () => `The invitation for ${email} is cancelled.`,
                      explain: (error) =>
                        error.code === "not_found" && "This invitation was already used or cancelled.",
                    })
                  }
                />
              ),
            }))}
          />
        ) : (
          <p className="px-edge py-6 text-muted">
            Nobody is waiting. New invitations show up here until someone accepts them.
          </p>
        )}
      </Section>
    </>
  );
}
