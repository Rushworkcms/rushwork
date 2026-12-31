import { count } from "@/lib/count";
import { PLACES } from "@/lib/environments";
import { problemText } from "@/lib/shapes";
import { together } from "@/lib/together";

export const RELEASE_STATES = {
  waiting: ["wait", "Waiting to start"],
  running: ["wait", "Running"],
  finished: ["success", "Finished"],
  failed: ["danger", "Failed, nothing changed"],
};
export const isOver = ({ state }) => state === "finished" || state === "failed";

export const place = (kind) => PLACES[kind].toLowerCase();
export const fromTo = ({ from, to }) => `${PLACES[from]} to ${place(to)}`;

/** "1 content type and 3 entries". */
export const moves = ({ types, entries }) =>
  together([types && count(types, "content type"), entries && count(entries, "entry", "entries")].filter(Boolean));

const SHORT = {
  new: "is new",
  restored: "comes back",
  retired: "is retired",
  gone: "goes away",
  changed: "has other rules",
  renamed: "has a new API name",
  kind_changed: "holds another kind of value",
};

/** What is different about a type, in a few words. */
export const inShort = ({ state, fields, changes }) =>
  state === "new" ? count(fields, "field") : changes.map(({ name, change }) => `${name} ${SHORT[change]}`).join(". ");

function whatHappens({ name, change, required, filled_in, old_key, new_key }, from) {
  if (change === "new") return `${name} is new and ${required ? "has to be filled in" : "may be empty"}.`;
  if (change === "restored") return `${name} comes back.`;
  if (change === "changed") return `${name} has other rules.`;
  if (change === "renamed") return `${name} gets the API name ${new_key}, so websites no longer find it as ${old_key}.`;
  if (change === "kind_changed") return `${name} holds another kind of value.`;
  const why = change === "retired" ? "is retired" : `does not exist in ${place(from)}`;
  const kept = filled_in
    ? ` ${filled_in} published ${filled_in === 1 ? "entry has" : "entries have"} a value there, and it stays in ${filled_in === 1 ? "its" : "their"} versions.`
    : "";
  return `${name} ${why}, so websites stop getting it at once.${kept}`;
}

/** What a release will do with a type, in full sentences. */
export const inFull = ({ state, fields, changes }, from) =>
  state === "new" ? `New. ${count(fields, "field")}.` : changes.map((field) => whatHappens(field, from)).join(" ");

const link = ({ other_title }) => `It links to ${other_title ?? "an entry without a title"}`;

/** The names for `problemWords`. `entries` are those of the release, because a problem does not say which type its entry has. */
export function namesOf(types, entries) {
  const find = (list, wanted) => list?.find(({ key }) => key === wanted);
  const fieldOf = ({ entry, path }) => {
    const of = entries.find(({ id }) => id === entry)?.type;
    return path && find(find(types, of)?.fields, path.split("/")[0]);
  };
  return {
    type: (key) => find(types, key)?.name ?? key,
    field: (problem) => fieldOf(problem)?.name,
    kind: (problem) => fieldOf(problem)?.shape.kind ?? "slug",
  };
}

/**
 * Why something cannot move, as `[in short, in full]`. `field(problem)` gives the name of the field that it is about,
 * `kind(problem)` its kind, and `type(key)` the name of a type. They come from `namesOf`.
 */
export function problemWords(problem, { from, to }, { field, kind, type }) {
  const [here, there] = [place(from), PLACES[to]];
  switch (problem.problem) {
    case "not_published":
      return [`Not published in ${here}`, `It is not published in ${here}, so there is nothing to move.`];
    case "gone":
      return ["The version is gone", "The version that was shown no longer exists."];
    case "entry_deleted":
      return ["Deleted", "This entry is deleted."];
    case "type_gone":
      return ["The type is deleted", "This content type was deleted. Leave it out."];
    case "types_not_released":
      return [
        `${there} does not have its type`,
        `${there} does not have the content type ${type(problem.type)} yet.${problem.can_add ? "" : ` ${PLACES[from]} does not have it either.`}`,
      ];
    case "component_missing":
      return [
        `It needs ${type(problem.other_type)}`,
        `It uses the component ${type(problem.other_type)}, which ${there.toLowerCase()} does not have yet.`,
      ];
    case "types_do_not_fit":
      return [
        "The types do not fit",
        `With this choice, components in ${there.toLowerCase()} would sit inside each other too deeply. Add the types that they belong to.`,
      ];
    case "review_needed":
      return [
        "It needs an approval",
        `${there} needs an approval for this type, and version ${problem.number} has none.`,
      ];
    case "main_language_first":
      return [
        "The main language is missing",
        `It has to be published in the main language first, in ${here} or in ${there.toLowerCase()}.`,
      ];
    case "link_missing": {
      const words = link(problem);
      const reason = problem.can_add ? "not chosen" : `not published in ${here}`;
      return [words, `${words}, which is not in ${there.toLowerCase()} and ${reason}.`];
    }
    case "taken_live": {
      const other = `another entry in ${there.toLowerCase()}${problem.other_title ? `, ${problem.other_title}` : ""}`;
      if (kind(problem) === "slug")
        return ["Its address is taken", `Its address belongs to ${other}. Move that one too, or change the address.`];
      return [
        `${field(problem)} is taken`,
        `${field(problem)} has the same value in ${other}. Move that one too, or change the value.`,
      ];
    }
    case "file_missing":
      return [
        "A file is missing",
        `${field(problem) ?? "A field"} has a file that was deleted. Remove it there and publish again.`,
      ];
    case "permission_denied":
      return ["No permission", "The person who started it may no longer do this."];
    case "project_archived":
      return ["Project archived", "The project was archived before the release ran."];
    case "project_suspended":
      return ["Project suspended", "The project was suspended before the release ran."];
    case "environment_archived":
      return ["Environment archived", "One of the two environments was archived before the release ran."];
  }
  // Everything that is about one value has a path. The rest is a fault of the server.
  if (!problem.path) return ["Something went wrong", "Something went wrong on our side. Start it again."];
  // The draft may have a value by now. What moves is the published version.
  if (problem.problem === "required") {
    const name = field(problem) ?? "A field";
    return [
      `${name} is empty`,
      `${name} is empty in the version that is published in ${here}. Publish the entry again with a value.`,
    ];
  }
  const words = problemText(problem);
  return [`${field(problem) ?? "A value"} needs fixing`, `${field(problem) ?? "A value"}: ${words}`];
}
