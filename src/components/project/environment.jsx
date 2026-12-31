"use client";

import Link from "next/link";

import { BackLink, News, PageHeader, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { STAGING_IS_BACK } from "@/components/project/environments";
import { ToEnvironment } from "@/components/project/other-environments";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Question } from "@/components/ui/question";
import { When } from "@/components/ui/when";
import { count } from "@/lib/count";
import { ENVIRONMENT_TEXT, PLACES } from "@/lib/environments";
import { mayRelease } from "@/lib/permissions";
import { useQuestions } from "@/lib/questions";
import { together } from "@/lib/together";

const ADDRESS = {
  preview_origin: {
    not_verified: [
      "This is no verified website of this environment. Write it with https:// and without a path.",
      "Enter a verified website",
    ],
  },
};

const ToRelease = ({ base, from = "development", to, variant, children }) => (
  <Button asChild variant={variant}>
    <Link href={`${base}/releases/new?from=${from}&to=${to}`}>{children}</Link>
  </Button>
);

/** `differences` compares development with this environment, or with production on the page of development. */
function Content({ base, environment, differences }) {
  const { kind, published, published_at } = environment;
  const live = kind === "production";
  const nothing = live
    ? ["Nothing is published", "Websites get an empty list."]
    : ["Nothing of its own is published", "Its websites get what is published in production."];
  const missing = differences?.entries.filter(({ state }) => state === "new").length;
  return (
    <SettingsGroup title="Content" description="What websites get right now.">
      <SettingsItem
        name={published ? `${published} published ${published === 1 ? "entry" : "entries"}` : nothing[0]}
        text={
          published ? (
            <>
              The last one was published <When inside at={published_at} />.
              {!live && " Where production has something newer, its websites get that."}
            </>
          ) : (
            nothing[1]
          )
        }
      >
        <ToEnvironment base={base} kind={kind} href={`${base}/content`}>
          Open content
        </ToEnvironment>
      </SettingsItem>
      {kind === "development" && differences && (
        <SettingsItem
          name="Compared with production"
          text={`${differences.more ? "More than " : ""}${count(missing, "entry is", "entries are")} not in production, ${count(differences.entries.length - missing, "has", "have")} another version there, and production has ${differences.only_there} that ${differences.only_there === 1 ? "is" : "are"} not here.`}
        >
          <ToRelease base={base} to="production">
            Compare with production
          </ToRelease>
        </SettingsItem>
      )}
    </SettingsGroup>
  );
}

const WHERE_TYPES_COME_FROM = {
  production: "The live website gets the types of the last release, not the newest ones.",
  staging: "Staging gets its types with a release.",
  development: "Development always uses the newest published types.",
};

function waitingTypes(types, kind) {
  const names = together(types.map(({ name }) => name));
  const one = types.length === 1;
  if (types.every(({ state }) => state === "new")) {
    return `${names} ${one ? "was" : "were"} added in development. Until you release ${one ? "it" : "them"}, nobody can publish ${one ? "an entry of it" : "entries of them"} to ${kind}.`;
  }
  return `${names} ${one ? "is" : "are"} different in development. Websites of ${kind} notice nothing until you release ${one ? "it" : "them"}.`;
}

/** `types` are those that differ from development, for people who may read content. */
function Types({ base, project, environment, types, mayRead }) {
  const { kind, released } = environment;
  return (
    <SettingsGroup title="Content types" description={WHERE_TYPES_COME_FROM[kind]}>
      {kind === "development" ? (
        <SettingsItem
          name="What you publish is seen here at once"
          text="It reaches staging and production only with a release."
        >
          {project.permissions.includes("types.manage") && (
            <Button asChild>
              <Link href={`${base}/types`}>Open content types</Link>
            </Button>
          )}
        </SettingsItem>
      ) : released ? (
        <SettingsItem
          name={released.number ? `Types of release ${released.number}` : count(released.types, "content type")}
          text={
            <>
              {released.number ? "Released" : "Copied without a release"} <When inside at={released.at} />
              {released.by && ` by ${released.by}`}.{released.number && ` ${count(released.types, "type")}.`}
            </>
          }
        >
          {released.release && mayRead && (
            <Button asChild>
              <Link href={`${base}/releases/${released.release}`}>Open release</Link>
            </Button>
          )}
        </SettingsItem>
      ) : (
        <SettingsItem name="No type is released yet" text="Until then, nothing can be published here." />
      )}
      {released && types?.length > 0 && (
        <SettingsItem
          name={`${count(types.length, "content type is", "content types are")} not released yet`}
          text={waitingTypes(types, kind)}
        >
          <ToRelease base={base} to={kind}>
            See the changes
          </ToRelease>
        </SettingsItem>
      )}
    </SettingsGroup>
  );
}

const NO_WEBSITE = {
  production: "Add one when its pages load content in the browser of a visitor.",
  staging: "Add one for the people who check content.",
  development: "A page on http://localhost needs no entry here.",
};
const NO_KEY = {
  production: "Your live website needs one of its own.",
  staging: "Each environment needs its own.",
  development: "Each environment needs its own.",
};

/** The one thing about these websites that matters most. */
function aboutWebsites(websites) {
  const lost = websites.find((one) => one.missing_since || one.state === "ended");
  if (lost) return `${lost.host} lost its DNS record.`;
  const waits = websites.find(({ state }) => state !== "verified");
  if (waits) return `${waits.host} waits for its DNS record.`;
  const main = websites.find(({ main }) => main);
  if (main) return `${main.host} is the main one.`;
  return websites.length > 3 ? "All of them are verified." : `${together(websites.map(({ host }) => host))}.`;
}

export function aboutKeys({ secret, open, last_used_at }) {
  const kinds = [secret && `${secret} secret`, open && `${open} public`].filter(Boolean);
  return (
    <>
      {together(kinds)}.{" "}
      {last_used_at ? (
        <>
          Last request <When inside at={last_used_at} />.
        </>
      ) : (
        "Never used."
      )}
    </>
  );
}

function Preview({ base, environment, mayChange, questions }) {
  const { asking, setNews, ask, close, router } = questions;
  const { id, kind, preview_origin, preview_works } = environment;
  if (asking === "preview") {
    return (
      <div>
        <Form
          method="PATCH"
          path={`${base}/environments/${id}`}
          words={ADDRESS}
          className="max-w-[480px] gap-4"
          onDone={(_, { preview_origin }) => {
            close();
            setNews(preview_origin ? `Previews of ${kind} use ${preview_origin}.` : `${PLACES[kind]} has no previews.`);
            router.refresh();
          }}
        >
          <FormField
            as={Field}
            label={`Website for previews of ${kind}, optional`}
            hint={
              kind === "development"
                ? "Such as http://localhost:4000, or a verified website."
                : "A verified website of this environment, such as https://www.example.com."
            }
            name="preview_origin"
            defaultValue={preview_origin ?? ""}
            autoFocus
          />
          <div className="flex flex-wrap gap-3">
            <SubmitButton working="Saving...">Save website</SubmitButton>
            <Button onClick={close}>Cancel</Button>
          </div>
        </Form>
      </div>
    );
  }
  return (
    <SettingsItem
      name="Website for previews"
      text={
        !preview_origin
          ? "None yet."
          : preview_works
            ? `${preview_origin} shows drafts of ${kind} inside of the Studio.`
            : `${preview_origin} is no verified website of ${kind} any more. Choose another one.`
      }
    >
      {mayChange && (
        <Button
          aria-label={preview_origin ? "Change website for previews" : undefined}
          onClick={(event) => ask("preview", event)}
        >
          {preview_origin ? "Change" : "Choose a website"}
        </Button>
      )}
    </SettingsItem>
  );
}

function Archive({ base, environment, questions }) {
  const { asking, setNews, ask, close, act } = questions;
  const { id, archived_at } = environment;
  const path = `${base}/environments/${id}`;
  return (
    <SettingsGroup
      title="Archive"
      description={archived_at ? "Its content is still here." : "You can reopen it at any time."}
    >
      {archived_at ? (
        <SettingsItem name="Reopen staging" text="Its websites and keys work again at once.">
          <Button
            variant="primary"
            onClick={async () => {
              const problem = await act("POST", `${path}/reopen`, { done: () => STAGING_IS_BACK });
              if (problem) setNews({ tone: "danger", text: problem });
            }}
          >
            Reopen staging
          </Button>
        </SettingsItem>
      ) : asking === "archive" ? (
        <Question
          title="Archive staging?"
          text="Its websites and keys stop at once. Its content stays, and you can read it. You can reopen staging at any time."
          yes="Archive staging"
          working="Archiving..."
          onNo={close}
          onYes={() =>
            act("POST", `${path}/archive`, {
              done: () => "Staging is archived. Production and development are unchanged.",
            })
          }
        />
      ) : (
        <SettingsItem name="Archive staging" text="Its websites and keys stop at once. Its content stays.">
          <Button variant="danger" onClick={(event) => ask("archive", event)}>
            Archive staging
          </Button>
        </SettingsItem>
      )}
    </SettingsGroup>
  );
}

/** `websites`, `keys`, `roles` and `differences` are there only for those who may see them. */
export function OneEnvironment({ project, base, environment, websites, keys, roles, differences }) {
  const questions = useQuestions();
  const { kind, archived_at } = environment;
  const may = (permission) => project.permissions.includes(permission) && project.state === "active";
  const mayChange = may("environments.manage") && !archived_at;
  // From development, a release goes on to production.
  const to = kind === "development" ? "production" : kind;
  const right = mayRelease(project, to);
  const mayStart = !archived_at && (right.types || right.entries);
  const noTypes = kind !== "development" && !environment.released && !archived_at;
  return (
    <>
      <News news={questions.news} />
      <BackLink href={`${base}/environments`}>All environments</BackLink>
      <PageHeader
        title={archived_at ? "Staging, archived" : PLACES[kind]}
        description={
          archived_at ? "Can be read, not changed. Its websites and keys do not work." : ENVIRONMENT_TEXT[kind]
        }
      >
        {mayStart && !noTypes && (
          <ToRelease base={base} to={to} variant="primary">
            New release
          </ToRelease>
        )}
      </PageHeader>
      {noTypes && (
        <Section>
          <div className="flex max-w-edge-600 flex-col items-start gap-5 px-edge py-6">
            <div>
              <h2 className="font-medium">Nothing can be published to {kind} yet</h2>
              <p className="text-muted">
                Its content types come with the first release. This way, a type that you are still changing never breaks{" "}
                {kind === "production" ? "your live website" : "the websites of staging"}.
              </p>
            </div>
            {right.types && (
              <ToRelease base={base} to={kind} variant="primary">
                Release content types
              </ToRelease>
            )}
          </div>
        </Section>
      )}
      {environment.published !== undefined && (
        <Content base={base} environment={environment} differences={differences} />
      )}
      {!noTypes && (
        <Types
          base={base}
          project={project}
          environment={environment}
          types={differences?.types}
          mayRead={project.permissions.includes("content.read")}
        />
      )}
      <SettingsGroup title="Who reads it" description="Only these, and nobody from another environment.">
        <SettingsItem
          name={environment.websites ? count(environment.websites, "website") : "No website"}
          text={
            environment.websites
              ? websites
                ? aboutWebsites(websites)
                : "Your role does not include seeing them."
              : NO_WEBSITE[kind]
          }
        >
          {websites && (
            <ToEnvironment base={base} kind={kind} href={`${base}/websites`}>
              Open websites
            </ToEnvironment>
          )}
        </SettingsItem>
        <SettingsItem
          name={environment.keys ? count(environment.keys, "API key") : "No API key"}
          text={environment.keys ? (keys ? aboutKeys(keys) : "Your role does not include seeing them.") : NO_KEY[kind]}
        >
          {keys && (
            <ToEnvironment base={base} kind={kind} href={`${base}/keys`}>
              Open keys
            </ToEnvironment>
          )}
        </SettingsItem>
        <Preview base={base} environment={environment} mayChange={mayChange} questions={questions} />
      </SettingsGroup>
      {roles && (
        <SettingsGroup title="Who may change it" description="Decided by the roles of the project.">
          <SettingsItem name={`Publish to ${kind}`} text={`${together(roles.publish)}.`} />
          <SettingsItem name={`Manage keys of ${kind}`} text={`${together(roles.keys)}.`}>
            <Button asChild>
              <Link href={`${base}/roles`}>Open roles</Link>
            </Button>
          </SettingsItem>
          {kind === "production" && (
            <SettingsItem name="Archive production" text="Not possible. Your live website depends on it." />
          )}
        </SettingsGroup>
      )}
      {kind === "staging" && may("environments.manage") && (
        <Archive base={base} environment={environment} questions={questions} />
      )}
    </>
  );
}
