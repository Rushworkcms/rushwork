export const TYPE_KINDS = {
  collection: ["Collection", "Many entries, such as articles or products."],
  single: ["Single", "One entry, such as the settings of your website."],
  component: ["Component", "A part that other types use, such as a quote or a picture with text."],
};

/** Turns the problem codes of a document into words. */
export const PROBLEMS = {
  required: "Fill this in before you publish.",
  too_long: "This is too long. Shorten it.",
  too_short: "This is too short. Write more.",
  too_many: "These are too many. Remove some.",
  too_few: "These are too few. Add more.",
  too_small: "This number is too small.",
  too_big: "This number is too big.",
  not_whole: "Use a whole number.",
  too_many_places: "This has too many digits after the point.",
  too_many_digits: "This number is too long to be kept exactly.",
  pattern: "This does not have the form that the field asks for.",
  invalid_email: "This is no email address.",
  json_too_large: "This is too large. Shorten it.",
  wrong_kind: "This value does not fit the field. Clear it and enter it again.",
  invalid_characters: "This has characters that cannot be shown. Type it by hand instead of pasting it.",
  invalid_date: "This is no date.",
  invalid_link: "This link does not work. Start with https://, mailto:, tel: or a slash.",
  invalid_slug: "Use small letters and digits, with single hyphens between them.",
  taken: "Another entry of this type has this address. Choose a different one.",
  unknown_option: "This option is no longer in the list. Choose another one.",
  unknown_entry: "A chosen entry was deleted. Remove it here.",
  unknown_file: "A chosen file was deleted, or this field no longer takes its kind. Remove it here.",
  unknown_type: "This kind of block is not allowed here any more. Remove it.",
  taken_live:
    "Another entry is on the website at this address. Publish that one with its new address first, or take it offline.",
  not_released: "This fits only the newest content type. Release the type first, or change the value.",
  not_allowed: "This text has formatting that cannot be stored. Paste it again without formatting.",
  chosen_already: "Another entry has chosen this one already. Choose a different one.",
  too_deep: "This is nested too deeply.",
  too_many_blocks: "This text has too many blocks. Remove some.",
  block_not_allowed: "This field does not take this kind of block. Remove it.",
  heading_too_large: "This field does not take a heading of this size. Use a smaller one.",
  table_too_large: "This table is too large. Remove rows or columns.",
  uneven_table: "The rows of this table differ in length. Give each row the same number of cells.",
  wrong_block: "This block cannot be read. Remove it and write it again.",
  same_key: "Two parts have the same ID. Remove one of them.",
  unknown_field: "This field no longer exists. Reload the page.",
};
const count = (number, one, many) => `${number} ${number === 1 ? one : many}`;
/** With what the field asks for, the words can say it. */
const EXPECTED = {
  too_big: (most) => `Use ${most} or less.`,
  too_small: (least) => `Use ${least} or more.`,
  too_long: (most) => `Use at most ${count(most, "character", "characters")}.`,
  too_short: (least) => `Use at least ${count(least, "character", "characters")}.`,
  too_many: (most) => `Keep at most ${most}.`,
  too_few: (least) => `Add more, until there are at least ${least}.`,
  too_many_places: (places) =>
    places ? `Use at most ${count(places, "digit", "digits")} after the point.` : "Use a whole number.",
  // The words of whoever made the field.
  pattern: (help) => help,
};
/** For fields in which no two entries may have the same. Without this rule only an address can be taken. */
const SAME = {
  taken: "Another entry of this type has the same value. Enter a different one.",
  taken_live:
    "Another entry is on the website with the same value. Publish that one with its new value first, or take it offline.",
};
/** The words for a problem as the server tells it: `{ problem, expected }`. `kind` is that of its field. */
export function problemText({ problem, expected }, kind = "slug") {
  if (kind !== "slug" && Object.hasOwn(SAME, problem)) return SAME[problem];
  if (expected != null && Object.hasOwn(EXPECTED, problem)) return EXPECTED[problem](expected);
  return Object.hasOwn(PROBLEMS, problem) ? PROBLEMS[problem] : "This value was not accepted. Check it.";
}

const UNFIT = {
  too_many_places: (places) =>
    places ? `has more than ${count(places, "decimal place", "decimal places")}` : "is no whole number",
  too_many_digits: () => "has too many digits",
  invalid_date: () => "is no day, such as 2026-12-29",
  unknown_option: () => "is no option of this field",
  wrong_kind: () => "cannot be read as this kind",
};
/** Why a value from before a field changed its kind does not fit, after "It" or "The earlier value". */
export const unfitText = ({ problem, expected }) =>
  Object.hasOwn(UNFIT, problem) ? UNFIT[problem](expected) : "does not fit this field";

export const isUnfit = ({ problem }) => Object.hasOwn(UNFIT, problem);

/** Without what every object has, because a type may be called "constructor". */
export const byKey = (types) => Object.assign(Object.create(null), ...types.map((type) => ({ [type.key]: type })));
export const active = ({ retired_at }) => !retired_at;

/** A name as it could be called in the API: small letters, digits and `_`. */
export const keyOf = (name) =>
  name
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^[_0-9]+|_+$/g, "")
    .slice(0, 40);

const KEY = {
  required: ["Type an API name.", "Type an API name"],
  too_long: ["Use at most 40 characters.", "Use a shorter API name"],
  invalid_key: ["Use small letters, digits and _, and start with a letter.", "Change the API name"],
  retired: [
    "A retired field has this API name. Bring that one back, or choose a different name.",
    "Choose a different API name",
  ],
};
const TOO_LONG = { too_long: ["Use at most 160 characters.", "Use a shorter text"] };

/** The words for the forms of types and fields. `what` is "type" or "field". */
export const formWords = (what) => ({
  key: { ...KEY, taken: [`Another ${what} has this API name.`, "Choose a different API name"] },
  name: {
    required: [`Type a name for the ${what}.`, `Type a name for the ${what}`],
    too_long: ["Use at most 80 characters.", "Use a shorter name"],
  },
  description: TOO_LONG,
  preview_path: {
    too_long: ["Use at most 200 characters.", "Use a shorter path"],
    invalid_path: [
      "A path starts with one / and has no spaces. In braces, only {slug}, {id} and {language} work.",
      "Change the path",
    ],
  },
  help: TOO_LONG,
  shape: {
    one_slug: ["A type can have only one address field, and a component has none.", "Choose another kind"],
    options_required: ["Add at least one option.", "Add an option"],
    same_option: ["Two options have the same API name.", "Give each option its own name"],
    invalid_option: ["Every option needs a name with letters from a to z in it.", "Name every option"],
    kinds_required: ["Choose at least one kind of file.", "Choose a kind of file"],
    types_required: ["Choose at least one.", "Choose at least one"],
    unknown_type: ["One of the chosen types no longer exists. Reload the page.", "Choose again"],
    contains_itself: ["A component cannot contain itself, also not through another one.", "Choose another component"],
    too_deep: ["Components can sit inside each other up to 5 levels deep.", "Choose another component"],
    invalid_limit: ["This limit is not possible.", "Change the limit"],
    invalid_pattern: ["This pattern cannot be read.", "Change the pattern"],
    pattern_too_large: ["This pattern is too large.", "Use a shorter pattern"],
    invalid_pattern_help: ["Say in one sentence what the pattern asks for.", "Explain the pattern"],
    not_in_earlier_form: ["The earlier form has no pictures, tables or checklists.", "Choose other blocks"],
    too_many: ["Use at most 100 options.", "Remove some options"],
    other_kind: ["Its values cannot become this kind. Add a new field instead.", "Choose another kind"],
    too_many_kinds: ["It has changed its kind five times already. Add a new field instead.", "Keep the kind"],
    chosen_twice: [
      "Some entries have chosen the same one, so this rule cannot start. Change those entries first.",
      "Allow the same entry several times",
    ],
  },
  localized: {
    has_entries: [
      "This can change only while the type has no entries. Add a new field instead.",
      "Undo the change of languages",
    ],
  },
});
