// Example answers of the Delivery API, made from the fields of a type. The values are placeholders, the form is real.
import { keyOf } from "@/lib/shapes";

const ID = "0199f3c2-5d1e-7a40-9a51-2f6d1c0b7e11";
const MOMENT = "2026-12-29T10:15:00Z";
const FILES = {
  image: ["picture.jpg", "image/jpeg", 1600, 900],
  video: ["film.mp4", "video/mp4", null, null],
  audio: ["sound.mp3", "audio/mpeg", null, null],
  file: ["document.pdf", "application/pdf", null, null],
};
/** Components can hold each other. An example shows the outer ones. */
const DEEPEST = 2;

const TEXT = {
  blocks: {
    blocks: [{ id: "a1", type: "paragraph", data: { text: [{ text: "A text with " }, { text: "bold", bold: true }] } }],
  },
  html: { blocks: [{ id: "a1", type: "paragraph", data: { text: "A text with <b>bold</b>" } }] },
  earlier: {
    type: "doc",
    content: [
      {
        type: "paragraph",
        content: [
          { type: "text", text: "A text with " },
          { type: "text", text: "bold", marks: [{ type: "bold" }] },
        ],
      },
    ],
  },
};
export const exampleText = (form = "earlier") => TEXT[form];

function part(key, types, depth) {
  const inner = types[key];
  return { ...(inner && depth < DEEPEST ? exampleContent(inner, types, depth + 1) : {}), _type: key };
}

/** "5" with two places is "5.00", as the server sends it. Kept as a text, so that no digit is lost. */
function withPlaces(value, places) {
  const [whole, part = ""] = String(value).split(".");
  return places ? `${whole}.${part.padEnd(places, "0")}` : whole;
}

function oneValue({ key, name, shape, settings = {} }, types, depth) {
  if (shape.kind === "decimal") {
    const values = [settings.default ?? shape.least ?? 1].flat().map((value) => withPlaces(value, shape.places));
    return Array.isArray(settings.default) ? values : values[0];
  }
  if (settings.default !== undefined && shape.kind !== "rich_text") return settings.default;
  switch (shape.kind) {
    case "slug":
      return keyOf(name).replaceAll("_", "-") || key;
    case "email":
      return "you@example.com";
    case "link":
      return "https://example.com";
    case "number":
      return shape.least ?? shape.most ?? 1;
    case "yes_no":
      return true;
    case "date":
      return MOMENT.slice(0, 10);
    case "date_time":
      return MOMENT;
    case "choice":
      return shape.options[0]?.key ?? "";
    case "rich_text":
      return exampleText(shape.form);
    case "json":
      return {};
    case "reference":
      return { id: ID, type: shape.types[0] ?? "" };
    case "media": {
      const kind = shape.kinds[0] ?? "image";
      const [file, content_type, width, height] = FILES[kind];
      return { id: ID, kind, name: file, content_type, url: `https://files.example.com/${file}`, width, height };
    }
    case "component":
      return part(shape.component, types, depth);
    default:
      return name;
  }
}

/** What a website gets of one field. */
export function exampleOf(field, types, depth = 0) {
  const { shape, settings = {} } = field;
  if (shape.kind === "blocks") return shape.components.map((key) => part(key, types, depth));
  const value = oneValue(field, types, depth);
  return shape.many && !(settings.default !== undefined && Array.isArray(value)) ? [value] : value;
}

/** A query that a website could send for this field, such as `where.price.from=5&sort=price`. */
export function exampleQuery(field) {
  const { key, shape } = field;
  const value = oneValue({ ...field, settings: {} }, {}, 0);
  const text = encodeURIComponent(value.id ?? value);
  return ["number", "decimal", "date", "date_time"].includes(shape.kind)
    ? `where.${key}.from=${text}&sort=${key}`
    : `where.${key}=${text}`;
}

/** `content` of one entry. Private and retired fields are not in it. */
export const exampleContent = (type, types, depth = 0) =>
  Object.fromEntries(
    type.fields
      .filter(({ retired, retired_at, settings }) => !retired && !retired_at && !settings?.private)
      .map((field) => [field.key, exampleOf(field, types, depth)]),
  );

export const exampleEntry = (type, types, language) => {
  const content = exampleContent(type, types);
  const address = type.fields.find(
    ({ shape, retired, retired_at }) => shape.kind === "slug" && !retired && !retired_at,
  );
  return {
    id: ID,
    type: type.key,
    slug: address ? content[address.key] : null,
    language,
    languages: [language],
    first_published_at: MOMENT,
    published_at: MOMENT,
    content,
  };
};
