"use client";

import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Choice } from "@/components/ui/choice";
import { Question } from "@/components/ui/question";
import { Status } from "@/components/ui/status";
import { TextArea } from "@/components/ui/text-area";
import { When } from "@/components/ui/when";
import { PLACES } from "@/lib/environments";
import { languageName } from "@/lib/languages";

const REVIEWS = {
  asked: ["wait", "Waiting for review"],
  approved: ["success", "Approved"],
  changes_wanted: ["warning", "Changes wanted"],
};

export const WaitsForReview = () => <Status tone="wait">Waiting for review</Status>;

const Quote = ({ children }) => <p className="text-sm wrap-anywhere whitespace-pre-line">{children}</p>;

/** What someone else said about the newest version. `children` are the buttons. */
export function ReviewPanel({ review, needed, number, children }) {
  const [tone, words] = REVIEWS[review?.state] ?? [];
  return (
    <section aria-label="Review" className="flex flex-col gap-1.5">
      <h2 className="font-medium">Review</h2>
      <div className="flex flex-col items-start gap-1 border-y py-2">
        {review ? (
          <>
            <Status tone={tone}>{words}</Status>
            {review.state !== "asked" && (
              <span className="text-sm text-muted">
                Version {number}, <When inside at={review.decided_at} />
                {review.decided_by && ` by ${review.decided_by}`}
              </span>
            )}
            {review.answer && <Quote>{review.answer}</Quote>}
            {review.state === "asked" && (
              <>
                <span className="text-sm text-muted">
                  Asked <When inside at={review.asked_at} />
                  {review.asked_by && ` by ${review.asked_by}`}
                </span>
                {review.note && <Quote>{review.note}</Quote>}
              </>
            )}
          </>
        ) : (
          <span className="text-sm text-muted">
            {needed
              ? `Someone else has to approve version ${number} before it goes to production.`
              : `Nobody was asked to look at version ${number}.`}
          </span>
        )}
        {children}
      </div>
    </section>
  );
}

/** `onAsk(note)` returns the text of a problem that belongs here. */
export function AskReviewQuestion({ number, language, several, onAsk, onNo }) {
  const [note, setNote] = useState("");
  return (
    <Question
      title={`Ask for a review of version ${number}${several ? ` in ${languageName(language)}` : ""}?`}
      text="It appears under Waiting for review in the content list. Whoever may review sees it there."
      yes="Ask for review"
      no="Not now"
      working="Asking..."
      tone="primary"
      onNo={onNo}
      onYes={() => onAsk(note)}
    >
      <TextArea
        id="review-note"
        label="Note for the reviewer, optional"
        rows={3}
        maxLength={1000}
        value={note}
        onChange={({ target }) => setNote(target.value)}
      />
    </Question>
  );
}

/** `onDecide(decision, answer)` returns the text of a problem that belongs here. */
export function ReviewQuestion({ number, language, several, note, onDecide, onNo }) {
  const [decision, setDecision] = useState("approved");
  const [answer, setAnswer] = useState("");
  return (
    <Question
      title={`Review version ${number}${several ? ` in ${languageName(language)}` : ""}`}
      text={note ? `Their note: ${note}` : "A newer version needs a new review."}
      yes={decision === "approved" ? "Approve version" : "Ask for changes"}
      no="Not now"
      working="Sending..."
      tone="primary"
      onNo={onNo}
      onYes={() => onDecide(decision, answer)}
    >
      <div className="flex flex-col gap-5">
        <Choice
          label="Your decision"
          name="decision"
          options={[
            ["approved", "It is good"],
            ["changes_wanted", "It needs changes"],
          ]}
          onChange={setDecision}
        />
        <TextArea
          id="review-answer"
          label={decision === "approved" ? "Note for the writer, optional" : "What should change?"}
          rows={3}
          maxLength={1000}
          value={answer}
          onChange={({ target }) => setAnswer(target.value)}
        />
      </div>
    </Question>
  );
}

// Why a plan did not happen. The codes come from the server.
const FAILED = {
  review_needed: "Nobody had approved the version.",
  permission_denied: "The person who planned it may no longer publish.",
  invalid_content: "A value that is needed to publish was missing or not right.",
  main_language_first: "The main language was not published yet.",
  types_not_released: "The environment did not have this content type.",
  environment_archived: "The environment is archived.",
  project_archived: "The project was archived.",
  project_suspended: "The project was suspended.",
};

export const planWords = ({ action, number }) => (action === "publish" ? `Publish version ${number}` : "Take offline");

/** When it happens, or why it did not. */
export function PlanMoment({ plan }) {
  if (!plan.failed) return <When at={plan.at} />;
  return (
    <span className="flex flex-col items-start">
      <Status tone="danger">Did not happen</Status>
      <span className="text-sm text-muted">
        {FAILED[plan.failed] ?? "Something stopped it. Plan it again."} Its time: <When at={plan.at} />
      </span>
    </span>
  );
}

/** The plans of one entry in one language. `mayPublish(kind)` says which can be cancelled, and `onCancel(plan, event)` asks first. */
export function PlannedList({ plans, mayPublish, onCancel }) {
  return (
    <div className="flex flex-col gap-1.5">
      <h2 className="font-medium">Planned</h2>
      <ul className="divide-y border-y">
        {plans.map((plan) => {
          const words = `${planWords(plan)}, ${PLACES[plan.environment].toLowerCase()}`;
          return (
            <li key={plan.id} className="flex flex-col items-start gap-1 py-2">
              <span>{words}</span>
              <span className="text-sm text-muted">
                <PlanMoment plan={plan} />
              </span>
              {mayPublish(plan.environment) && (
                <Button
                  size="compact"
                  className="mt-1"
                  aria-label={`${plan.failed ? "Remove" : "Cancel plan"}: ${words}`}
                  onClick={(event) => onCancel(plan, event)}
                >
                  {plan.failed ? "Remove" : "Cancel plan"}
                </Button>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
