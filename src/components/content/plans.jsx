"use client";

import { PLACES } from "@/components/content/publish";
import { entryTitle } from "@/components/content/reference";
import { PlanMoment, planWords } from "@/components/content/workflow";
import { News, PageHeader, Section } from "@/components/layout/page";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Question } from "@/components/ui/question";
import { RowAction, RowName } from "@/components/ui/row-actions";
import { TextLink } from "@/components/ui/text-link";
import { languageName } from "@/lib/languages";
import { useQuestions } from "@/lib/questions";

const COLUMNS = [
  { name: "Entry", width: "w-[32%] @max-3xl:w-auto" },
  { name: "What", wide: true },
  { name: "Where", wide: true },
  { name: "When", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

export function Plans({ project, base, plans }) {
  const { asking, news, ask, close, act } = useQuestions();
  const mayPublish = project.permissions.includes("content.publish") && project.state === "active";
  return (
    <>
      <News news={news} />
      <PageHeader title="Planned" description="What is published or taken offline later, the next one first." />
      <Section>
        {plans.length ? (
          <DataTable
            label="Planned"
            columns={COLUMNS}
            rows={plans.map((plan) => {
              const title = entryTitle(plan);
              const words = `${planWords(plan)} in ${languageName(plan.language)}`;
              const place = PLACES[plan.environment];
              return {
                id: plan.id,
                cells: [
                  <RowName
                    key="entry"
                    href={`${base}/content/${plan.entry}?language=${plan.language}`}
                    name={title}
                    under={plan.planned_by && `Planned by ${plan.planned_by}`}
                  >
                    <NarrowOnly>
                      {words}, {place.toLowerCase()}. <PlanMoment plan={plan} />
                    </NarrowOnly>
                  </RowName>,
                  words,
                  place,
                  <PlanMoment key="when" plan={plan} />,
                  mayPublish && (
                    <RowAction
                      key="cancel"
                      aria-label={`${plan.failed ? "Remove" : "Cancel"} the plan for ${title}`}
                      onClick={(event) => ask(plan.id, event)}
                    >
                      {plan.failed ? "Remove" : "Cancel"}
                    </RowAction>
                  ),
                ],
                below: asking === plan.id && (
                  <Question
                    title={plan.failed ? "Remove this plan from the list?" : "Cancel this plan?"}
                    text="The entry stays as it is."
                    yes={plan.failed ? "Remove plan" : "Cancel plan"}
                    no="Keep it"
                    working="Working..."
                    onNo={close}
                    onYes={() =>
                      act("DELETE", `${base}/plans/${plan.id}`, { done: () => `The plan for ${title} is gone.` })
                    }
                  />
                ),
              };
            })}
          />
        ) : (
          <p className="max-w-[664px] px-4 py-6 text-muted md:px-8">
            Nothing is planned. Open an entry, choose Publish and then a time.{" "}
            <TextLink href={`${base}/content`}>Go to the content</TextLink>
          </p>
        )}
      </Section>
    </>
  );
}
