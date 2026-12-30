"use client";

import { useEffect } from "react";

import { entryTitle } from "@/components/content/reference";
import { BackLink, News, PageHeader, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CopyButton } from "@/components/ui/copy-button";
import { Facts } from "@/components/ui/facts";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";
import { Note } from "@/components/ui/note";
import { Question } from "@/components/ui/question";
import { TextLink } from "@/components/ui/text-link";
import { When } from "@/components/ui/when";
import { languageName } from "@/lib/languages";
import { MEDIA_KINDS, pictureAt, refusedText, sizeText } from "@/lib/media";
import { leaveNews } from "@/lib/news";
import { thingName } from "@/lib/problems";
import { useQuestions } from "@/lib/questions";

function Look({ file, description }) {
  if (file.kind === "image") {
    return (
      <img
        src={pictureAt(file, 1280)}
        alt={description || "No description yet"}
        width={file.width}
        height={file.height}
        className="h-auto max-h-[480px] w-auto max-w-full rounded-md object-contain"
      />
    );
  }
  if (file.kind === "video") {
    return (
      <video
        controls
        preload="metadata"
        src={file.url}
        aria-label={description || file.name}
        className="max-h-[480px] max-w-full rounded-md"
      />
    );
  }
  if (file.kind === "audio") {
    return <audio controls preload="metadata" src={file.url} aria-label={file.name} className="w-full max-w-[480px]" />;
  }
  return (
    <Button asChild>
      <a href={file.url}>Download</a>
    </Button>
  );
}

export function MediaFile({ project, base, file, uses, types, languages }) {
  const { news, setNews, ask, asking, close, act, router } = useQuestions();
  const may = (permission) => project.permissions.includes(permission) && project.state === "active";
  const main = languages.find(({ main }) => main).code;
  const ready = file.state === "ready";
  const waits = file.state === "checking";
  const shows = ["image", "video"].includes(file.kind);

  useEffect(() => {
    if (!waits) return;
    const timer = setInterval(() => router.refresh(), 2000);
    return () => clearInterval(timer);
  }, [waits, router]);

  return (
    <>
      <News news={news} />
      <BackLink href={`${base}/media`}>All media</BackLink>
      <PageHeader title={<span className="wrap-anywhere">{file.name}</span>} />
      <div className="grid border-t lg:grid-cols-[minmax(0,1fr)_300px]">
        <div className="flex min-w-0 flex-col gap-8 px-edge pt-6 pb-10">
          {ready ? (
            <Look file={file} description={file.descriptions[main]} />
          ) : (
            <Note tone={file.state === "refused" ? "danger" : "wait"}>
              {file.state === "refused"
                ? `${refusedText(file.problem)} It is removed after a day.`
                : waits
                  ? "The server checks this file. That takes a few seconds."
                  : "The upload did not end. If nothing more arrives, it is removed after a day."}
            </Note>
          )}
          {ready && may("media.upload") && (
            <Form
              method="PATCH"
              path={`${base}/media/${file.id}`}
              words={thingName("file", 160)}
              prepare={({ name, ...texts }) => ({
                name,
                descriptions: Object.fromEntries(
                  languages.map(({ code }) => [code, texts[`shows-${code}`] ?? file.descriptions[code] ?? ""]),
                ),
              })}
              explain={(error) =>
                error.fields?.descriptions && {
                  name: `shows-${main}`,
                  text: "A description has at most 500 characters, and only ones that can be shown.",
                }
              }
              onDone={() => {
                setNews("Saved.");
                router.refresh();
              }}
              className="max-w-[560px] gap-6"
            >
              <FormField
                as={Field}
                label="Name"
                name="name"
                defaultValue={file.name}
                hint="Only people in this project see it. The address stays the same."
              />
              {shows &&
                languages.map(({ code }) => (
                  <FormField
                    key={code}
                    as={Field}
                    label={languages.length > 1 ? `What it shows, in ${languageName(code)}` : "What it shows"}
                    name={`shows-${code}`}
                    lang={code}
                    maxLength={500}
                    defaultValue={file.descriptions[code] ?? ""}
                    hint={
                      code === main
                        ? "Screen readers say this to people who do not see it. Leave it empty when it is only decoration."
                        : undefined
                    }
                  />
                ))}
              <SubmitButton working="Saving..." className="self-start">
                Save
              </SubmitButton>
            </Form>
          )}
        </div>
        <aside
          aria-label="About this file"
          className="flex min-w-0 flex-col gap-7 border-t px-edge pt-6 pb-10 lg:border-t-0 lg:border-l lg:px-6"
        >
          <Facts
            narrow
            rows={[
              ...(file.kind ? [["Kind", MEDIA_KINDS[file.kind][0]]] : []),
              ["Size", sizeText(file.bytes)],
              ...(file.width ? [["Pixels", `${file.width} by ${file.height}`]] : []),
              [
                "Uploaded",
                <span key="uploaded">
                  <When at={file.uploaded_at} />
                  {file.uploaded_by && ` by ${file.uploaded_by}`}
                </span>,
              ],
            ]}
          />
          {ready && (
            <div className="flex flex-col gap-1.5">
              <h2 className="font-medium">Address</h2>
              <p className="text-sm text-muted">Everyone who has it can open the file.</p>
              <code className="font-mono text-sm break-all">{file.url}</code>
              <CopyButton text={file.url} size="compact" className="self-start">
                Copy address
              </CopyButton>
            </div>
          )}
          <div className="flex flex-col gap-1.5">
            <h2 className="font-medium">Used by</h2>
            {uses.entries.length ? (
              <ul className="divide-y border-y">
                {uses.entries.slice(0, 8).map((entry) => (
                  <li key={entry.id} className="py-2">
                    <TextLink href={`${base}/content/${entry.id}`}>{entryTitle(entry)}</TextLink>
                    <span className="block text-sm text-muted">
                      {types.find(({ key }) => key === entry.type)?.name}
                    </span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="text-muted">No entry shows it.</p>
            )}
            {(uses.entries.length > 8 || uses.more) && (
              <p className="text-sm text-muted">And others. These are the ones that changed last.</p>
            )}
          </div>
        </aside>
      </div>
      {may("media.delete") && (
        <SettingsGroup title="Delete" description="For good. A deleted file cannot be restored.">
          {asking === "delete" ? (
            <Question
              title={`Delete ${file.name}?`}
              text="Its address stops working. Copies that browsers and other servers keep can stay for a while."
              yes="Delete file"
              working="Deleting..."
              onNo={close}
              onYes={() =>
                act("DELETE", `${base}/media/${file.id}`, {
                  explain: (error) =>
                    (error.code === "is_share_picture" &&
                      "It is the share picture of your websites. Choose another one in the settings first.") ||
                    (error.code === "in_use" &&
                      "Entries show it. Take it out of them first. They are listed under Used by."),
                  done: () => {
                    leaveNews(`${file.name} is deleted.`);
                    router.push(`${base}/media`);
                  },
                })
              }
            />
          ) : (
            <SettingsItem
              name="Delete this file"
              text={uses.entries.length ? "Entries show it. Take it out of them first." : "No entry shows it."}
            >
              {!uses.entries.length && (
                <Button variant="danger" onClick={(event) => ask("delete", event)}>
                  Delete file
                </Button>
              )}
            </SettingsItem>
          )}
        </SettingsGroup>
      )}
    </>
  );
}
