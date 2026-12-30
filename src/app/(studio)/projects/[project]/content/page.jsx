import { Entries } from "@/components/content/entries";
import { chosenEnvironment } from "@/lib/chosen-environment";
import { projectPage } from "@/lib/project-page";

export const metadata = { title: "Content" };

const STATES = ["draft", "changed", "live", "review"];
const one = (value) => (typeof value === "string" && value ? value : undefined);

export default async function ContentPage({ params, searchParams }) {
  const [given, environment] = await Promise.all([
    searchParams,
    params.then(({ project }) => chosenEnvironment(project)),
  ]);
  const filters = Object.fromEntries(["type", "state", "q", "after"].map((name) => [name, one(given[name])]));
  if (!STATES.includes(filters.state)) filters.state = undefined;
  filters.deleted = given.deleted === "true" ? "true" : undefined;
  const { state, ...others } = filters;
  // One list on the screen, two questions for the server.
  const asked = { environment, ...others, ...(state === "review" ? { review_asked: "true" } : { state }) };
  const query = new URLSearchParams(Object.entries(asked).filter(([, value]) => value));
  return projectPage(params, "content", { types: "/types", list: `/entries?${query}` }, ({ list, types, ...data }) => (
    <Entries {...data} {...list} types={types.types} filters={filters} environment={environment} />
  ));
}
