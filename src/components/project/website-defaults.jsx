"use client";

import { useRef, useState } from "react";
import { useRouter } from "next/navigation";

import { MediaField } from "@/components/content/media-field";
import { SettingsHeader } from "@/components/project/settings-header";
import { News, Section, SettingsGroup } from "@/components/layout/page";
import { CheckRow } from "@/components/ui/check-row";
import { Field } from "@/components/ui/field";
import { Form, FormField, SubmitButton, useProblem } from "@/components/ui/form";
import { TextArea } from "@/components/ui/text-area";
import { languageName } from "@/lib/languages";
import { useNews } from "@/lib/news";
import { longerThan, thingName } from "@/lib/problems";

const PICTURE = { kinds: ["image"] };
const WORDS = {
  ...thingName("website"),
  title_pattern: {
    title_missing: [
      "Every page would get the same title. Write {title} where the title of the entry belongs.",
      "Write {title} in the title of a page",
    ],
    required: ["Write {title} where the title of the entry belongs.", "Write {title} in the title of a page"],
    too_long: ["Use at most 80 characters.", "Use a shorter title"],
  },
  share_picture: {
    not_a_picture: ["This picture is no longer in the library. Choose another one.", "Choose another share picture"],
  },
  descriptions: {
    unknown_language: [
      "Someone removed a language while this page was open. Reload the page.",
      "Reload the page, because a language is gone",
    ],
  },
};
const fieldOf = (code) => `description-${code}`;

function SharePicture(props) {
  return <MediaField problem={useProblem("share_picture")} {...props} />;
}

export function WebsiteDefaults({ project, base, saved, languages }) {
  const router = useRouter();
  const [news, setNews] = useNews();
  const { value, changed_at } = saved;
  const [picture, setPicture] = useState(value.share_picture);
  // The version that this page shows. The server refuses a change to an older one.
  const at = useRef(changed_at);
  const locked = project.state !== "active";
  const isNew = !changed_at;

  return (
    <>
      <News news={news} />
      <SettingsHeader base={base} current={`${base}/settings/website`} />
      <Form
        method="PATCH"
        path={`${base}/settings`}
        className="gap-0"
        words={WORDS}
        check={(values) => {
          const long = languages.find(({ code }) => longerThan(160, values[fieldOf(code)]));
          return (
            long && {
              name: fieldOf(long.code),
              text: "Use at most 160 characters.",
              short: "Use a shorter description",
            }
          );
        }}
        prepare={(values) => ({
          website: {
            changed_at: at.current,
            value: {
              name: values.name,
              title_pattern: values.title_pattern,
              descriptions: Object.fromEntries(languages.map(({ code }) => [code, values[fieldOf(code)]])),
              share_picture: picture ?? null,
              search_engines: values.search_engines === "yes",
            },
          },
        })}
        onDone={({ website }) => {
          at.current = website.changed_at;
          setNews("Saved. Your websites get the new texts with their next request.");
          router.refresh();
          window.scrollTo(0, 0);
        }}
      >
        <fieldset disabled={locked} className="contents">
          <SettingsGroup
            title="Texts for search engines"
            description="Used where a page of your website has none of its own."
          >
            <div className="flex max-w-[480px] flex-col gap-5">
              <FormField
                as={Field}
                label="Name of the website"
                name="name"
                hint={isNew ? "This is only a suggestion. Your websites get it once you save." : undefined}
                defaultValue={isNew ? project.name : value.name}
              />
              <FormField
                as={Field}
                label="Title of a page"
                name="title_pattern"
                hint="{title} stands for the title of the entry."
                defaultValue={isNew ? `{title} | ${project.name}` : value.title_pattern}
              />
            </div>
          </SettingsGroup>
          <SettingsGroup
            title="Description"
            description="One for each language of the project. At most 160 characters."
          >
            <div className="flex max-w-[480px] flex-col gap-5">
              {languages.map(({ code, main }) => (
                <FormField
                  key={code}
                  as={TextArea}
                  id={fieldOf(code)}
                  name={fieldOf(code)}
                  label={main ? `${languageName(code)}, the main language` : languageName(code)}
                  rows={3}
                  lang={code}
                  defaultValue={value.descriptions[code] ?? ""}
                />
              ))}
            </div>
          </SettingsGroup>
          <SettingsGroup
            title="Share picture"
            description="Shown when someone shares a page without a picture of its own."
          >
            {/* The field has a search of its own. Enter in it must not save the page. */}
            <div
              className="max-w-[480px]"
              onKeyDown={(event) => {
                if (event.key === "Enter" && event.target.tagName === "INPUT") event.preventDefault();
              }}
            >
              <SharePicture
                base={base}
                id="share_picture"
                label="Picture"
                hint="From the media of this project. 1200 x 630 pixels fit best."
                shape={PICTURE}
                value={picture}
                disabled={locked}
                mayUpload={project.permissions.includes("media.upload")}
                onChange={setPicture}
              />
            </div>
          </SettingsGroup>
          <SettingsGroup title="Search engines" description="Your website has to follow this. Rushwork only tells it.">
            <CheckRow
              name="search_engines"
              value="yes"
              label="Search engines may list this website"
              why="Development and staging always say no."
              defaultChecked={value.search_engines}
            />
          </SettingsGroup>
        </fieldset>
        {!locked && (
          <Section>
            <div className="flex flex-wrap items-center gap-3 px-edge py-5 md:py-6">
              <SubmitButton working="Saving...">Save website defaults</SubmitButton>
              <p className="max-w-[520px] text-muted">
                Your websites get this with their next request, at{" "}
                <code className="font-mono text-sm">/delivery/v1/site</code>.
              </p>
            </div>
          </Section>
        )}
      </Form>
    </>
  );
}
