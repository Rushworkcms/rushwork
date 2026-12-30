"use client";

import { useRef } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { SettingsHeader } from "@/components/project/settings-header";
import { News, Section, SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CheckRow } from "@/components/ui/check-row";
import { Form, SubmitButton } from "@/components/ui/form";
import { languageName } from "@/lib/languages";
import { useNews } from "@/lib/news";
import { together } from "@/lib/together";

export function ContentDefaults({ project, base, saved, languages }) {
  const router = useRouter();
  const [news, setNews] = useNews();
  // The version that this page shows. The server refuses a change to an older one.
  const at = useRef(saved.changed_at);
  const locked = project.state !== "active";
  const main = languageName(languages.find((language) => language.main).code);

  return (
    <>
      <News news={news} />
      <SettingsHeader base={base} current={`${base}/settings/content`} />
      <Form
        method="PATCH"
        path={`${base}/settings`}
        className="gap-0"
        prepare={({ needs_review }) => ({
          content: { changed_at: at.current, value: { needs_review: needs_review === "yes" } },
        })}
        onDone={({ content }) => {
          at.current = content.changed_at;
          setNews("Saved. It counts for every content type that is created from now on.");
          router.refresh();
        }}
      >
        <SettingsGroup title="New content types" description="Types that exist already keep what they have.">
          <CheckRow
            name="needs_review"
            value="yes"
            label="Someone else has to approve content before it goes live"
            why="Each type can still choose for itself. Production waits for the approval, the other environments do not."
            defaultChecked={saved.value.needs_review}
            disabled={locked}
          />
        </SettingsGroup>
        <SettingsGroup title="Languages" description="Texts are written in these.">
          <SettingsItem
            name={together(languages.map(({ code }) => languageName(code)))}
            text={
              languages.length > 1
                ? `${main} is the main language. An entry without a translation stays out of the other ones.`
                : "It is the main language. Every entry starts in it."
            }
          >
            {project.permissions.includes("types.manage") && (
              <Button asChild>
                <Link href={`${base}/languages`}>Open languages</Link>
              </Button>
            )}
          </SettingsItem>
        </SettingsGroup>
        {!locked && (
          <Section>
            <div className="px-edge py-5 md:py-6">
              <SubmitButton working="Saving...">Save content defaults</SubmitButton>
            </div>
          </Section>
        )}
      </Form>
    </>
  );
}
