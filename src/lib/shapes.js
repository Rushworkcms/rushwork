/** The words for each kind of field. The server owns the list and checks every value. */
export const KINDS = {
  text: ["Text", "One line. The first text field names the entry."],
  long_text: ["Long text", "Several lines without formatting."],
  rich_text: ["Rich text", "Headings, lists, links and emphasis."],
  slug: ["Address", "The last part of a page address. No two entries of a type share one."],
  number: ["Number", "A price, a count or an order."],
  yes_no: ["Yes or no", "One box to tick."],
  date: ["Date", "A day without a time."],
  date_time: ["Date and time", "A moment, stored in UTC."],
  choice: ["Choice", "One or more of a fixed list."],
  link: ["Link", "A web address, an email address, a phone number or a path on your website."],
  media: ["Media", "Pictures, videos, sound or documents from the media library."],
  reference: ["Reference", "Other entries, such as the author of an article."],
  component: ["Component", "A group of fields that several types share."],
  blocks: ["Blocks", "Components of different kinds, in the order the editor chooses."],
};

export const TYPE_KINDS = {
  collection: ["Collection", "Many entries, such as articles or products."],
  single: ["Single", "One entry, such as the settings of your website."],
  component: ["Component", "A part that other types use, such as a quote or a picture with text."],
};

/** Turns the problem codes of a document into words. */
export const PROBLEMS = {
  required: "Fill this in before you publish.",
  too_long: "This is too long. Shorten it.",
  too_many: "These are too many. Keep at most 200.",
  too_small: "This number is too small.",
  too_big: "This number is too big.",
  not_whole: "Use a whole number.",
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
  main_language_only: "This value belongs to the main language.",
  not_allowed: "This text has formatting that cannot be stored. Paste it again without formatting.",
  too_deep: "Lists and quotes are nested too deeply.",
  unknown_field: "This field no longer exists. Reload the page.",
};
/** With the shape of the field, a number says which ones it takes. */
export function problemText(code, { least, most } = {}) {
  if (code === "too_big" && Number.isFinite(most)) return `Use ${most} or less.`;
  if (code === "too_small" && Number.isFinite(least)) return `Use ${least} or more.`;
  return PROBLEMS[code] ?? "This value was not accepted. Check it.";
}

export const byKey = (types) => Object.fromEntries(types.map((type) => [type.key, type]));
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
    too_many: ["Use at most 100 options.", "Remove some options"],
  },
  localized: {
    has_entries: [
      "This can change only while the type has no entries. Add a new field instead.",
      "Undo the change of languages",
    ],
  },
});
