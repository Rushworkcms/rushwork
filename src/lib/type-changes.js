// What a draft or a version did to a field, in words.
import { count } from "@/lib/count";
import { aboutField, conditionOf, conversionOf, startWords } from "@/lib/types";

export const listed = (names) =>
  names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : (names[0] ?? "");
const upper = (text) => text && text[0].toUpperCase() + text.slice(1);

/** What a setting is called in the middle of a sentence. */
const NAMES = {
  name: "name",
  help: "help text",
  required: "rule for publishing",
  localized: "setting for languages",
  shortest: "smallest length",
  longest: "largest length",
  pattern: "pattern",
  whole: "rule for whole numbers",
  least: "smallest number",
  most: "largest number",
  fewest: "smallest number of items",
  places: "number of decimal places",
  options: "list of options",
  kinds: "list of file kinds",
  types: "list of types",
  component: "component",
  components: "list of components",
  blocks: "list of blocks",
  largest_heading: "largest heading",
  form: "form on websites",
  many: "number of values",
  once: "rule for choosing entries",
  default: "start value",
  placeholder: "example",
  unit: "unit",
  section: "section",
  width: "width",
  visible_when: "condition",
  private: "setting for websites",
  filter: "setting for filters",
  unique: "rule for equal values",
};
const settingName = (name) => NAMES[name] ?? name.replaceAll("_", " ");
const FORMS = { blocks: "blocks", html: "blocks with HTML", earlier: "the earlier form" };

/** What websites notice of another kind. The others look the same to them. */
const FOR_WEBSITES = {
  "number decimal": ({ places }) => `Websites get the text ${(1250).toFixed(places)} instead of the number 1250.`,
  "number text": () => "Websites get the text 1250 instead of the number 1250.",
  "text number": () => "Websites get a number instead of a text.",
  "text decimal": ({ places }) => `Websites still get a text, such as ${(1250).toFixed(places)}.`,
  "text date": () => "Websites still get a text, such as 2026-12-29.",
  "text choice": () => "Websites get the API name of an option instead of the text.",
  "long_text rich_text": () => "Websites get blocks instead of a text.",
  "rich_text long_text": () => "Websites get one plain text instead of the formatted one.",
  "date date_time": () => "Websites get 2026-12-29T00:00:00Z instead of 2026-12-29.",
  "date_time date": () => "Websites get 2026-12-29 instead of 2026-12-29T10:00:00Z.",
  "yes_no text": () => "Websites get the text true instead of the value true.",
};
// These belong to one kind, so with another kind they are no change of their own.
const OF_THE_KIND = ["kind", "many", "places", "whole", "options", "kinds", "types", "component", "form", "blocks"];

function kindWords({ shape, settings }, { shape: old }, kinds) {
  // Websites get nothing of a private field, so nothing changes for them.
  const hidden = settings.private;
  if (shape.kind === old.kind) {
    const [now, websites] = shape.many
      ? ["Takes several values now.", "Websites get a list instead of one value."]
      : ["Takes one value now.", "Websites get the first one instead of a list."];
    return hidden ? now : `${now} ${websites}`;
  }
  const name = (kind) => kinds[kind]?.name ?? kind;
  const places = shape.kind === "decimal" ? `, with ${count(shape.places, "decimal place")}` : "";
  const websites = !hidden && FOR_WEBSITES[`${old.kind} ${shape.kind}`]?.(shape);
  return [`The kind changes from ${name(old.kind)} to ${name(shape.kind)}${places}.`, websites]
    .filter(Boolean)
    .join(" ");
}

/** Fields whose new kind shows less than what was written, with why. */
export const losses = (notes, fields, before, kinds) =>
  notes
    .filter(({ changes }) => changes.includes("kind_changed"))
    .flatMap(({ id, name }) => {
      const [now, old] = [fields, before].map((list) => list.find((field) => field.id === id));
      const way = now && old && !now.retired && conversionOf(old, now.shape, kinds);
      return way?.loses ? [{ name, explanation: way.explanation }] : [];
    });

/** Sentences for the settings that differ. Those without words of their own say only that they are new. */
function sentences(names, now, before, fields) {
  const said = {
    name: () => `Called ${now.name} instead of ${before.name}.`,
    required: () => (now.required ? "Needed to publish now." : "No longer needed to publish."),
    localized: () => (now.localized ? "Different in each language now." : "The same in all languages now."),
    private: () =>
      now.settings.private
        ? "Private now. Websites get the same answer as for a field that does not exist."
        : "No longer private. Websites get its values.",
    filter: () =>
      now.settings.filter
        ? "Prepared for filters and sorting."
        : "No longer prepared for filters and sorting, so those take longer.",
    unique: () =>
      now.settings.unique
        ? "No two entries can have the same value, once the entries that exist are checked."
        : "Several entries can have the same value now.",
    form: () => {
      const [form, old] = [now, before].map(({ shape }) => shape.form ?? "earlier");
      const more = old === "earlier" ? " Editors can use checklists, pictures and tables from then on." : "";
      return `Websites get ${FORMS[form]} instead of ${FORMS[old]}.${more}`;
    },
    default: () =>
      now.settings.default === undefined
        ? "No value to start with any more."
        : `New entries start with ${startWords(now.settings.default, now.shape)}.`,
    visible_when: () =>
      now.settings.visible_when ? `${upper(conditionOf(now, fields))}, and hidden otherwise.` : "Always shown now.",
    pattern: () => (now.shape.pattern ? `Has a pattern: ${now.shape.pattern.help}` : "No pattern any more."),
    longest: () => (now.shape.longest ? `At most ${count(now.shape.longest, "character")}.` : "No limit of its own."),
    shortest: () => (now.shape.shortest ? `At least ${count(now.shape.shortest, "character")}.` : "May be short now."),
    least: () => (now.shape.least != null ? `${now.shape.least} or more.` : "No smallest number any more."),
    most: () => (now.shape.most != null ? `At most ${now.shape.most}.` : "No largest number any more."),
    once: () =>
      now.shape.once ? "Each entry can be chosen only once now." : "Several entries can choose the same one now.",
    fewest: () => (now.shape.fewest ? `At least ${now.shape.fewest}.` : "No smallest number of items any more."),
    places: () => `${count(now.shape.places, "decimal place")} instead of ${before.shape.places}.`,
  };
  const own = names.filter((name) => Object.hasOwn(said, name)).map((name) => said[name]());
  const others = names.filter((name) => !Object.hasOwn(said, name)).map(settingName);
  return [...own, ...(others.length ? [`New ${listed(others)}.`] : [])].join(" ");
}

/** One change of the review: `{ text, renamed }`. `renamed` is `[new, old]`, because names of the API have their own look. */
export function changeWords(note, now, before, words) {
  const has = (change) => note.changes.includes(change);
  if (has("new")) {
    const when = now.settings.visible_when && now.required;
    const about = aboutField(
      when ? { ...now, required: false, settings: { ...now.settings, visible_when: null } } : now,
      words,
    );
    return {
      text: `New. ${about}.${when ? ` Needed when ${conditionOf(now, words.fields).replace("shown when ", "")}, and hidden otherwise.` : ""}`,
    };
  }
  const other = has("kind_changed");
  const settings = other ? note.settings.filter((name) => !OF_THE_KIND.includes(name)) : note.settings;
  const parts = [
    other && !has("retired") && kindWords(now, before, words.kinds),
    has("retired") && "Retired. Editors stop seeing it, and websites no longer get it. Its values are kept.",
    has("restored") && "Back, with the values it had.",
    !has("retired") && settings.length > 0 && sentences(settings, now, before, words.fields),
  ];
  return { text: parts.filter(Boolean).join(" "), renamed: has("renamed") && [note.key, note.old_key] };
}

const SHORT = { new: "is new", retired: "is retired", restored: "is back", renamed: "has a new API name" };

/** One line for a version in the list, such as "Supplier note is new, Stock is retired". */
export function versionWords({ changes, moved, fields }) {
  if (!changes) return `First version, ${count(fields, "field")}`;
  const parts = changes.map(({ name, changes: [change], settings }) => {
    if (SHORT[change]) return `${name} ${SHORT[change]}`;
    if (change === "kind_changed") return `${name} has another kind`;
    return settings.length === 1 ? `${name} has a new ${settingName(settings[0])}` : `${name} has new settings`;
  });
  if (moved) parts.push(parts.length ? "the order is new" : "The order is new");
  return parts.join(", ") || "The same fields";
}

/** What the server says about a draft that cannot be published. `setting` and `problem` are its words. */
const PROBLEMS = {
  key: {
    required: "It has no API name.",
    invalid_key: "Its API name can have small letters, digits and _, and has to start with a letter.",
    too_long: "Its API name is longer than 40 characters.",
    taken: "Another field already has this API name.",
    retired: "A retired field already has this API name. Bring that one back, or choose a different name.",
  },
  name: { required: "It has no name.", too_long: "Its name is longer than 80 characters." },
  help: { too_long: "Its help is longer than 160 characters." },
  shape: { types_required: "It has nothing to choose from. Choose at least one content type or component." },
  localized: { has_entries: "The languages of an address can change only while the type has no entries." },
  visible_when: {
    unknown_field:
      "Its condition needs a field that is retired or no longer there. Bring that one back, or remove the condition.",
    not_possible: "Its condition needs a field of the kind Yes or no or Choice.",
    chain: "Its condition needs a field that has a condition itself. Choose another field, or remove one of them.",
    other_language: "The field of its condition has another setting for languages. Give both the same one.",
    private:
      "The field of its condition is private, so websites could tell its value. Make this field private too, or choose another one.",
    unknown_option: "Its condition names an option that is no longer in the list.",
  },
  default: { required: "Its start value is empty." },
  filter: {
    private: "It is private, so websites cannot filter by it. Turn one of the two off.",
    too_many_filters: "A type has at most 15 fields for filters and sorting. Turn it off in another one.",
    not_in_components: "Websites cannot filter by a field inside a component.",
  },
  unique: {
    has_default: "Every new entry would get the same start value. Remove that, or let entries have the same value.",
    not_in_components: "A field inside a component cannot have the rule that no two entries are the same.",
  },
};

export function draftProblem({ setting, problem }, shapeWords, valueWords) {
  const own = PROBLEMS[setting]?.[problem];
  if (own) return own;
  if (setting === "shape") return shapeWords[problem]?.[0] ?? "One of its rules is not possible.";
  if (setting === "default") return `Its start value does not fit. ${valueWords({ problem })}`;
  if (problem === "too_long") return `Its ${settingName(setting)} is too long.`;
  if (problem === "not_possible") return `This kind of field cannot have a ${settingName(setting)}.`;
  return `Check its ${settingName(setting)}.`;
}

/** The part of the inspector where a problem is solved. */
export const tabOf = (setting) =>
  ["key", "name", "help"].includes(setting)
    ? "General"
    : ["shape", "localized", "unique"].includes(setting)
      ? "Rules"
      : ["private", "filter"].includes(setting)
        ? "API"
        : "Appearance";
