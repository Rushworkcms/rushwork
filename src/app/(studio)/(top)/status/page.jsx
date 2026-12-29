import { PageHeader, Section } from "@/components/layout/page";
import { CheckAgain } from "@/components/studio/check-again";
import { Status } from "@/components/ui/status";
import { readHealth } from "@/lib/api-server";

export const metadata = { title: "Status" };

const PARTS = [
  {
    key: "api",
    name: "Rushwork server",
    up: "Answers requests from this Studio.",
    down: "Does not answer. Start it, or check RUSHWORK_API_URL.",
  },
  {
    key: "database",
    name: "PostgreSQL",
    up: "Holds all content, accounts and waiting jobs.",
    down: "Does not answer. Nothing can be read or saved until it is back.",
    unknown: "Can be checked once the Rushwork server answers.",
  },
  {
    key: "redis",
    name: "Redis",
    up: "Shares limits between several servers.",
    down: "Does not answer. Rushwork still works, and each server counts limits by itself.",
    off: "REDIS_URL is not set. That is fine for one server.",
    unknown: "Can be checked once PostgreSQL answers.",
  },
];

const WORDS = {
  up: ["success", "Running"],
  down: ["danger", "Not running"],
  off: ["muted", "Not used"],
  unknown: ["muted", "Not checked"],
};

export default async function StatusPage() {
  const status = await readHealth();
  return (
    <>
      <PageHeader title="Status" description="The three parts Rushwork runs on.">
        <CheckAgain />
      </PageHeader>
      <Section>
        <ul>
          {PARTS.map((part) => {
            const state = status[part.key];
            const [tone, words] = WORDS[state];
            return (
              <li
                key={part.key}
                className="flex items-start justify-between gap-x-6 gap-y-2 border-b px-4 py-4 max-md:flex-col md:px-8"
              >
                <div>
                  <h2 className="font-medium">{part.name}</h2>
                  <p className="text-muted">{part[state]}</p>
                </div>
                <Status tone={part.key === "redis" && state === "down" ? "warning" : tone}>{words}</Status>
              </li>
            );
          })}
        </ul>
      </Section>
    </>
  );
}
