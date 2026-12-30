"use client";

import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { leaveNews } from "@/lib/news";
import { NEEDS, PERMISSION_GROUPS } from "@/lib/permissions";
import { thingName } from "@/lib/problems";
import { useQuestions } from "@/lib/questions";

const WORDS = {
  ...thingName("role", 40),
  description: { too_long: ["Use at most 160 characters.", "Use a shorter description"] },
};

/** A right for production is nothing without the one it belongs to. So it switches that on, and goes off with it. */
function keepTogether({ target }) {
  for (const [more, first] of Object.entries(NEEDS)) {
    const box = (value) => target.form.querySelector(`input[name="permission"][value="${value}"]`);
    if (target.value === more && target.checked && !box(first).disabled) box(first).checked = true;
    if (target.value === first && !target.checked && !box(more).disabled) box(more).checked = false;
  }
}

/** `role` is empty for a new one. */
export function Role({ project, base, role }) {
  const { asking, news, ask, close, act, router } = useQuestions();
  const mine = project.permissions;
  // The server asks for the same: a role can only hold what its editor holds.
  const mayChange =
    mine.includes("roles.manage") && project.state === "active" && !role?.owner && (!role || role.yours_to_give);
  const people =
    role?.members === 1 ? "1 person has" : `${role?.members || "Nobody"} ${role?.members ? "people have" : "has"}`;

  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/roles`}>All roles</BackLink>
      <PageHeader
        title={role?.name ?? "Create role"}
        description={
          !role
            ? "Choose what people with this role may do. You can only include what you may do yourself."
            : role.owner
              ? "Owners hold every permission. This role cannot be changed or removed."
              : mayChange
                ? `${people} this role. A change counts from their next click.`
                : mine.includes("roles.manage")
                  ? "This role holds permissions that you do not have, so you cannot change it."
                  : "You can see this role. Your own role does not include changing it."
        }
      />
      <Form
        method={role ? "PATCH" : "POST"}
        path={role ? `${base}/roles/${role.id}` : `${base}/roles`}
        className="gap-0"
        words={WORDS}
        prepare={({ name, description }) => ({
          name,
          description,
          permissions: [...document.querySelectorAll('input[name="permission"]:checked')].map(({ value }) => value),
        })}
        explain={(error) =>
          error.code === "permission_denied" && "A role can only hold permissions that you have yourself."
        }
        onDone={(_, { name }) => {
          leaveNews(role ? `The role ${name} is saved. It counts from each person's next click.` : `${name} is ready.`);
          router.push(`${base}/roles`);
          router.refresh();
          return "leaving";
        }}
      >
        {mayChange && (
          <SettingsGroup title="Name" description="How people see this role.">
            <div className="flex max-w-[480px] flex-col gap-5">
              <FormField as={Field} label="Role name" name="name" defaultValue={role?.name} autoFocus={!role} />
              <FormField as={Field} label="Description, optional" name="description" defaultValue={role?.description} />
            </div>
          </SettingsGroup>
        )}
        {PERMISSION_GROUPS.map((group) => (
          <SettingsGroup key={group.name} title={group.name} description={group.text}>
            <fieldset disabled={!mayChange} onChange={keepTogether}>
              <legend className="sr-only">{group.name}</legend>
              {group.items.map(([key, label]) => (
                <CheckRow
                  key={key}
                  name="permission"
                  value={key}
                  label={label}
                  detail={key}
                  defaultChecked={role?.owner || role?.permissions.includes(key) || key === "project.read"}
                  disabled={mayChange && !mine.includes(key)}
                  why={
                    mayChange &&
                    !mine.includes(key) &&
                    "You do not have this permission yourself, so you cannot give it."
                  }
                />
              ))}
            </fieldset>
          </SettingsGroup>
        ))}
        {mayChange && (
          <Section>
            <div className="flex flex-wrap gap-3 px-edge py-5 md:py-6">
              <SubmitButton working="Saving...">{role ? "Save role" : "Create role"}</SubmitButton>
              <Button onClick={() => router.push(`${base}/roles`)}>Cancel</Button>
            </div>
          </Section>
        )}
      </Form>
      {role && mayChange && (
        <SettingsGroup title="Remove" description="Only while nobody has this role.">
          {asking === "remove" ? (
            <Question
              title={`Remove the role ${role.name}?`}
              text="Waiting invitations with this role stop working."
              yes="Remove role"
              working="Removing..."
              onNo={close}
              onYes={() =>
                act("DELETE", `${base}/roles/${role.id}`, {
                  explain: (error) =>
                    error.code === "role_in_use" && "Someone still has this role. Give them another one first.",
                  done: () => {
                    leaveNews(`The role ${role.name} is removed.`);
                    router.push(`${base}/roles`);
                  },
                })
              }
            />
          ) : (
            <SettingsItem
              name="Remove this role"
              text={role.members ? `${people} this role. Give them another one first.` : "Nobody has it."}
            >
              {!role.members && (
                <Button variant="danger" onClick={(event) => ask("remove", event)}>
                  Remove role
                </Button>
              )}
            </SettingsItem>
          )}
        </SettingsGroup>
      )}
    </>
  );
}
