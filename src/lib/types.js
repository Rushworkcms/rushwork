// The fields of a type as the builder holds them. The server checks every one of them again.
import { count } from "@/lib/count";
import { valueOf } from "@/lib/document";
import { blocksOf, refusedKind } from "@/lib/rich-text";
import { keyOf } from "@/lib/shapes";

const same = (one, other) => JSON.stringify(one) === JSON.stringify(other);

/** Only what is set, in one order, so two fields that mean the same are the same text. */
const plain = (value) =>
  Array.isArray(value)
    ? value.map(plain)
    : value && typeof value === "object"
      ? Object.fromEntries(
          Object.keys(value)
            .sort()
            // A start value and a condition can be "No", which is not the same as nothing.
            .filter((key) => value[key] != null && (value[key] !== false || ["default", "is"].includes(key)))
            .map((key) => [key, plain(value[key])]),
        )
      : value;
export const sameField = (one, other) => same(plain(one), plain(other));

/** What a draft holds of a field. `uid` names it in the page, also before the server gave it an ID. */
export const draftField = ({ id, uid = id, key, name, help, shape, required, localized, settings, ...field }) => ({
  uid,
  ...(id && { id }),
  key,
  name,
  help: help ?? "",
  shape,
  required,
  localized,
  settings: settings ?? {},
  retired: field.retired ?? Boolean(field.retired_at),
});

/** What the server takes. */
export const toSend = ({ uid: _, asks: __, ...field }) => field;

/** The same field with other settings. An empty one is left out. */
export function withSettings(field, changes) {
  const settings = { ...field.settings, ...changes };
  for (const [name, value] of Object.entries(settings)) {
    if (value === undefined || value === null || value === "" || (value === false && name !== "default")) {
      delete settings[name];
    }
  }
  return { ...field, settings };
}

/** The change that leads from the published kind of a field to `shape` and keeps its values, or nothing. */
export const conversionOf = (before, shape, kinds) =>
  kinds[before.shape.kind]?.conversions.find(
    ({ kind, many }) => kind === shape.kind && (many === undefined || many === shape.many),
  );
export const isOtherKind = (field, before) =>
  field.shape.kind !== before.shape.kind || Boolean(field.shape.many) !== Boolean(before.shape.many);

/** What changes in a field that gets another kind. Rules and settings that the new kind knows too stay. */
export function withKind({ shape, settings }, kind, before) {
  const back = before.shape.kind === kind.kind;
  const rules = Object.entries(shape).filter(([rule, value]) => kind.rules.includes(rule) && value != null);
  // The limits of a decimal are texts, so that every digit stays.
  const kept = rules.map(([rule, value]) => [
    rule,
    kind.kind === "decimal" && typeof value === "number" ? String(value) : value,
  ]);
  const known = Object.entries(settings).filter(([name]) => name !== "default" && kind.settings.includes(name));
  return {
    shape: back ? before.shape : { ...kind.start, ...Object.fromEntries(kept) },
    settings: {
      ...Object.fromEntries(known),
      ...(back && "default" in before.settings && { default: before.settings.default }),
    },
  };
}

/** The name in the API for this name, with a number when another field has it already. */
export function freeKey(name, others) {
  const taken = new Set(others.map(({ key }) => key));
  const made = keyOf(name);
  if (!taken.has(made)) return made;
  for (let number = 2; ; number += 1) {
    const next = `${made.slice(0, 36)}_${number}`;
    if (!taken.has(next)) return next;
  }
}

/**
 * Another name in the API. The conditions of the other fields follow it.
 * While somebody types, two fields can have the same name for a moment. `asks` keeps which of them a condition means.
 */
export const withKey = (fields, uid, key) =>
  fields.map((field) => {
    if (field.uid === uid) return { ...field, key };
    const when = field.settings.visible_when;
    if (!when) return field;
    const named = fields.filter((other) => other.key === when.field);
    const asked = named.find((other) => other.uid === field.asks) ?? named.find(({ retired }) => !retired);
    const next = asked?.uid === uid ? withSettings(field, { visible_when: { ...when, field: key } }) : field;
    return { ...next, asks: asked?.uid };
  });

/** Fields that decide whether `field` shows: they have no condition of their own and the same setting for languages. A private one would tell websites its value, unless they do not get `field` either. */
export const mayDecide = (field, fields) =>
  fields.filter(
    (other) =>
      other.uid !== field.uid &&
      !other.retired &&
      ["yes_no", "choice"].includes(other.shape.kind) &&
      !other.settings.visible_when &&
      (!other.settings.private || field.settings.private) &&
      other.localized === field.localized,
  );

/** Whether a field shows beside these values. The server decides the same way when it publishes. */
export function isShown(field, fields, values) {
  const when = field.settings?.visible_when;
  if (!when) return true;
  const value = valueOf(values, when.field);
  if (typeof when.is === "boolean") return (value ?? false) === when.is;
  return [value ?? []].flat().some((option) => when.is.includes(option));
}

/** What a new entry or block of this type starts with. */
export const startValues = (type) =>
  Object.fromEntries(
    (type?.fields ?? [])
      .filter(({ retired_at, settings }) => !retired_at && settings?.default !== undefined)
      .map(({ key, settings }) => [key, settings.default]),
  );

/** Goes through the components and blocks inside of a document. `change(type, values)` returns the new values. */
function through(types, type, values, change) {
  const inside = (value, part) => through(types, types[part], value, change);
  const next = { ...values };
  for (const { key, shape } of type?.fields ?? []) {
    const value = valueOf(values, key);
    if (!value) continue;
    if (Array.isArray(value) && ["component", "blocks"].includes(shape.kind)) {
      next[key] = value.map((block) => inside(block, block._type));
    } else if (shape.kind === "component") next[key] = inside(value, shape.component);
  }
  return change(type, next);
}

/** The server fills in a start value where a new entry says nothing. Somebody who emptied the field says `null`. */
export const withEmptied = (types, type, document) =>
  through(types, type, document, (type, values) => ({
    ...Object.fromEntries(Object.keys(startValues(type)).map((key) => [key, null])),
    ...values,
  }));

/**
 * A document written for one version of the types, for another one. A renamed field takes its value along.
 * `before` and `after` map keys to types.
 */
export function follow(before, after, type, document) {
  const next = Object.values(after);
  return through(before, type, document, (type, values) => {
    const now = next.find(({ id }) => id === type?.id);
    if (!now) return values;
    const known = type.fields.map((field) => [field.key, now.fields.find(({ id }) => id === field.id)]);
    const names = new Map(known.filter(([, field]) => field).map(([key, field]) => [key, field.key]));
    return Object.fromEntries(Object.entries(values).map(([key, value]) => [names.get(key) ?? key, value]));
  });
}

/** Blocks in the texts of an entry that their fields no longer take, such as "tables in Details". */
export function refusedTexts(types, type, document) {
  const found = [];
  through(types, type, document, (of, values) => {
    for (const { key, name, shape, retired_at } of of?.fields ?? []) {
      if (shape.kind !== "rich_text" || retired_at) continue;
      const kinds = blocksOf(valueOf(values, key)).map((block) => refusedKind(block, shape));
      for (const kind of kinds.filter(Boolean)) found.push(`${kind.toLowerCase()} in ${name}`);
    }
    return values;
  });
  return [...new Set(found)];
}

/** What changed for somebody who is writing an entry, in sentences. */
export function whatChanged(before, after, isWritten) {
  const words = [`${after.name} changed to version ${after.version} while you were writing.`];
  const list = (names) => (names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0]);
  for (const field of after.fields.filter(({ retired_at }) => !retired_at)) {
    const old = before.fields.find(({ id }) => id === field.id);
    if (!old || old.name === field.name) continue;
    words.push(`${old.name} is now called ${field.name}${isWritten(field) ? ", and your text is in it" : ""}.`);
  }
  const open = ({ fields }) => fields.filter(({ retired_at }) => !retired_at);
  const missing = (list, other) =>
    list.filter(({ id }) => !other.some((field) => field.id === id)).map(({ name }) => name);
  const [fresh, gone] = [missing(open(after), open(before)), missing(open(before), open(after))];
  if (fresh.length) words.push(`${list(fresh)} ${fresh.length > 1 ? "are" : "is"} new.`);
  if (gone.length) words.push(`${list(gone)} ${gone.length > 1 ? "are" : "is"} no longer in the form.`);
  return [...words, "Nothing is saved yet, so look at the form and save again."].join(" ");
}

/** Fields below each other, as `[{ section, fields }]`. Those with the same section stand together. */
export function inSections(fields) {
  const groups = [];
  let named = false;
  for (const field of fields) {
    const section = field.settings?.section ?? null;
    named ||= section !== null;
    // Before the first section there is no heading. Later ones without a section are the other fields.
    const name = section ?? (named ? "" : null);
    const group = groups.find((group) => group.section === name);
    if (group) group.fields.push(field);
    else groups.push({ section: name, fields: [field] });
  }
  return groups;
}

/** Such as "shown when On sale is Yes". */
export function conditionOf({ settings: { visible_when: when } }, fields) {
  const source = fields.find(({ key }) => key === when.field);
  const name = source?.name ?? when.field;
  if (typeof when.is === "boolean") return `shown when ${name} is ${when.is ? "Yes" : "No"}`;
  const options = when.is.map((key) => source?.shape.options?.find((option) => option.key === key)?.name ?? key);
  return `shown when ${name} is ${options.join(" or ")}`;
}

/** A start value in words. */
export function startWords(value, shape) {
  if (value === true) return "Yes";
  if (value === false) return "No";
  if (shape.kind === "choice") {
    return [value]
      .flat()
      .map((key) => shape.options.find((option) => option.key === key)?.name ?? key)
      .join(" and ");
  }
  return typeof value === "object" ? "a text" : String(value);
}

/** What a person wants to know about a field without opening it. `kinds` and `types` map their keys. */
export function aboutField({ shape, required, localized, settings = {} }, { kinds, types, fields }) {
  const inside = [...(shape.types ?? []), ...(shape.components ?? []), shape.component].filter(Boolean);
  return [
    kinds[shape.kind]?.name ?? shape.kind,
    shape.kind === "decimal" && count(shape.places, "place", "places"),
    inside.length > 0 && inside.map((key) => types[key]?.name ?? key).join(" or "),
    settings.unit,
    shape.many && "several",
    shape.once && "each entry only once",
    required && "needed to publish",
    settings.unique && "no two entries the same",
    localized && "different in each language",
    settings.visible_when && conditionOf({ settings }, fields),
    settings.default !== undefined && `starts as ${startWords(settings.default, shape)}`,
    settings.filter && "filter and sort",
    settings.private && "private",
  ]
    .filter(Boolean)
    .join(", ");
}

/** What is different from the published type, as one word for the list, or nothing. */
export function markOf(field, published) {
  const before = published.find(({ id }) => id === field.id);
  if (!before) return field.retired ? null : "new";
  if (field.retired) return before.retired ? null : "retired";
  if (isOtherKind(field, before)) return "kind_changed";
  if (before.key !== field.key) return "renamed";
  return sameField(toSend(before), toSend(field)) ? null : "changed";
}

/** Such as "Draft with 4 changes". */
export const draftWords = (changes) =>
  changes ? `Draft with ${count(changes, "change", "changes")}` : "Draft without changes";

/** The address of a type. The page for a new one is called "new", so a type of that name goes by its ID. */
export const typePath = (base, { key, id }) => `${base}/types/${key === "new" ? id : key}`;
export const findType = (types, word) =>
  types.find(({ key }) => key === word && word !== "new") ?? types.find(({ id }) => id === word);
