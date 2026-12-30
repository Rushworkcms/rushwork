"use client";

import Link from "next/link";

import { ArchiveQuestion, PROJECT_STATES, lastOwnerText } from "@/components/project/projects";
import { SettingsHeader } from "@/components/project/settings-header";
import { News, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { TextArea } from "@/components/ui/text-area";
import { Day } from "@/components/ui/when";
import { leaveNews } from "@/lib/news";
import { DESCRIPTION, thingName } from "@/lib/problems";
import { useQuestions } from "@/lib/questions";
import { together } from "@/lib/together";

const AGAIN = " If you confirmed your password more than 10 minutes ago, we ask for it first.";

export function General({ project, base, me, first }) {
  const { asking, news, setNews, ask, close, act, router } = useQuestions(first);
  const { name, description, slug, owner, owners } = project;
  const leaving = !owner
    ? "You lose access at once."
    : owners.length === 1
      ? "Not possible while you are the only owner."
      : `The other ${owners.length === 2 ? "owner keeps" : "owners keep"} it running.`;
  const archived = project.state === "archived";
  const opener = (id) => ({ "aria-expanded": asking === id, onClick: (event) => ask(id, event) });

  function leaveTo(path, text) {
    leaveNews(text);
    router.push(path);
  }

  return (
    <>
      <News news={news} />
      <SettingsHeader base={base} current={`${base}/settings`} />
      <SettingsGroup title="Name and description" description="Shown to the people in the project, never to visitors.">
        <SettingsItem
          name="Project name"
          text={
            archived ? "An archived project cannot be renamed." : "Everyone in the project sees the change at once."
          }
        >
          {!archived && (
            <Form
              method="PATCH"
              path={base}
              words={thingName("project")}
              onDone={() => {
                setNews("The name is saved.");
                router.refresh();
              }}
              className="gap-3 md:w-[400px]"
            >
              <div className="flex items-start gap-2">
                <FormField as={Field} label="Project name" hideLabel name="name" defaultValue={name} />
                <SubmitButton working="Saving...">Save name</SubmitButton>
              </div>
            </Form>
          )}
        </SettingsItem>
        {archived ? (
          <SettingsItem name="Description" text={description || "None."} />
        ) : (
          <Form
            method="PATCH"
            path={base}
            words={DESCRIPTION}
            onDone={() => {
              setNews("The description is saved.");
              router.refresh();
            }}
            className="items-start gap-3"
          >
            <div className="w-full">
              <FormField
                as={TextArea}
                id="description"
                name="description"
                label="Description"
                hint="At most 160 characters."
                rows={3}
                defaultValue={description}
              />
            </div>
            <SubmitButton variant="secondary" working="Saving...">
              Save description
            </SubmitButton>
          </Form>
        )}
        <SettingsItem
          name="Page address"
          text={
            <>
              <code className="font-mono text-sm break-all text-foreground">/projects/{slug}</code>
              <br />
              It never changes, so bookmarks keep working.
            </>
          }
        />
      </SettingsGroup>

      <SettingsGroup title="Ownership" description="Owners can do everything, and only they can add owners.">
        <SettingsItem name={owners.length === 1 ? "1 owner" : `${owners.length} owners`} text={`${together(owners)}.`}>
          {project.permissions.includes("members.read") && (
            <Button asChild>
              <Link href={`${base}/members`}>See members</Link>
            </Button>
          )}
        </SettingsItem>
      </SettingsGroup>

      <SettingsGroup
        title="Archive, leave or delete"
        description="These take effect at once. An archived project can be reopened at any time, a deleted one restored for 30 days."
      >
        {owner &&
          (archived ? (
            <SettingsItem
              name={PROJECT_STATES.archived[1]}
              text={
                <>
                  Since <Day at={project.state_since} />. When you reopen it, its keys work again, except those that
                  ended or were revoked.
                </>
              }
            >
              <Button
                variant="primary"
                onClick={async () => {
                  const problem = await act("POST", `${base}/reopen`, { done: () => `${name} is open again.` });
                  if (problem) setNews({ tone: "danger", text: problem });
                }}
              >
                Reopen project
              </Button>
            </SettingsItem>
          ) : asking === "archive" ? (
            <ArchiveQuestion
              name={name}
              onNo={close}
              onYes={() =>
                act("POST", `${base}/archive`, {
                  at: `${base}/settings?ask=archive`,
                  done: () => `${name} is archived.`,
                })
              }
            />
          ) : (
            <SettingsItem
              name="Archive this project"
              text="Everyone can still read it, nobody can change it, and its API keys stop. You can reopen it at any time."
            >
              <Button {...opener("archive")}>Archive project</Button>
            </SettingsItem>
          ))}

        {asking === "leave" ? (
          <Question
            title={`Leave ${name}?`}
            text={`${owner ? "The other owners keep it running. " : ""}You lose access at once. To come back, you need a new invitation.`}
            yes="Leave project"
            working="Leaving..."
            onNo={close}
            onYes={() =>
              act("DELETE", `${base}/members/${me}`, {
                explain: (error) => error.code === "last_owner" && lastOwnerText(slug),
                done: () => leaveTo("/projects", `You left ${name}.`),
              })
            }
          />
        ) : (
          <SettingsItem name="Leave this project" text={leaving}>
            <Button variant="danger" {...opener("leave")}>
              Leave project
            </Button>
          </SettingsItem>
        )}

        {owner &&
          (asking === "delete" ? (
            <DeleteQuestion
              name={name}
              onNo={close}
              onYes={(typed) =>
                act("DELETE", base, {
                  body: { name: typed },
                  at: `${base}/settings?ask=delete`,
                  explain: (error) =>
                    error.fields?.name &&
                    `This is not the name of the project. Type ${name}, with the same capital letters.`,
                  done: () => leaveTo("/projects", `${name} is deleted. You can restore it for 30 days.`),
                })
              }
            />
          ) : (
            <SettingsItem
              name="Delete this project"
              text="It closes for everyone. An owner can restore it for 30 days, then it is erased."
            >
              <Button variant="danger" {...opener("delete")}>
                Delete project
              </Button>
            </SettingsItem>
          ))}
      </SettingsGroup>
    </>
  );
}

function DeleteQuestion({ name, onYes, onNo }) {
  return (
    <Question
      title={`Delete ${name}?`}
      text={`It closes at once for all its members. Its API keys stop, so websites that use them get no more content, and waiting invitations are cancelled. An owner can restore it for 30 days. After that, everything in it is erased for good.${AGAIN}`}
      yes="Delete project"
      working="Deleting..."
      onNo={onNo}
      onYes={() => onYes(document.getElementById("confirm").value)}
    >
      <Field label={`Type ${name} to confirm`} name="confirm" spellCheck={false} />
    </Question>
  );
}
