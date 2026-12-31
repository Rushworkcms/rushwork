// A document is plain JSON. A path is a list of field keys, and inside a list the `_key` of a block.
import { compareTexts, wordsOf } from "@/lib/rich-text";

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
/** Only what the document itself holds. A field may be called "constructor", and every object has one. */
const own = (value, key) => (isObject(value) && Object.hasOwn(value, key) ? value[key] : undefined);
const step = (value, part) => (Array.isArray(value) ? value.find(({ _key }) => _key === part) : own(value, part));

export const readAt = (document, path) => path.reduce(step, document);
export { own as valueOf };

/** A copy with another value at this path. `undefined` takes the value away. */
export function writeAt(document, [part, ...rest], value) {
  if (Array.isArray(document)) {
    return document.map((block) => (block._key === part ? writeAt(block, rest, value) : block));
  }
  const next = rest.length ? writeAt(own(document, part) ?? {}, rest, value) : value;
  const { [part]: _, ...others } = document ?? {};
  return next === undefined ? others : { ...others, [part]: next };
}

/** The blocks and components on the way to a place, as `{ path, name, type }`. `types` maps keys to types. */
export function trail(types, type, document, path) {
  const steps = [];
  let of = type;
  let field = null;
  path.forEach((part, index) => {
    const here = path.slice(0, index + 1);
    if (field) {
      // Only a list gets here, and `part` is the key of one of its blocks.
      of = types[readAt(document, here)?._type];
      steps.push({ path: here, name: of?.name ?? part, type: of });
      field = null;
      return;
    }
    field = of?.fields.find(({ key }) => key === part);
    if (field?.shape.kind === "component" && !field.shape.many) {
      of = types[field.shape.component];
      steps.push({ path: here, name: field.name, type: of });
      field = null;
    }
  });
  return steps;
}

export const newKey = () => crypto.randomUUID().replaceAll("-", "").slice(20);

/** One line that tells blocks of the same kind apart. */
export function summary(type, value) {
  for (const { key, shape, retired_at } of type?.fields ?? []) {
    if (retired_at) continue;
    const here = own(value, key);
    if (["text", "long_text", "link", "email"].includes(shape.kind) && here) return here;
    if (shape.kind === "rich_text" && here) return wordsOf(here);
  }
  return "";
}

const words = (value) => {
  if (value === undefined || value === null) return "";
  if (value === true) return "Yes";
  if (value === false) return "No";
  if (isObject(value)) return JSON.stringify(value);
  return Array.isArray(value) ? value.join(", ") : String(value);
};
const isBlocks = (value) => Array.isArray(value) && isObject(value[0]);

/**
 * What differs between two documents of the same type, as `{ path, name, before, after }`.
 * With `list`, before and after are IDs from that list of the API.
 * `types` maps keys to types. Blocks are followed by their key, so a moved block is no change of its text.
 */
export function compare(types, type, before, after, path = [], names = []) {
  return (type?.fields ?? []).flatMap(({ key, name, shape }) => {
    const [old, now] = [own(before, key), own(after, key)];
    if (JSON.stringify(old) === JSON.stringify(now)) return [];
    const at = [...path, key];
    const called = [...names, name];
    if (isBlocks(old) || isBlocks(now)) return compareBlocks(types, old ?? [], now ?? [], at, called);
    if (shape.kind === "rich_text") return compareText(old, now, at, called);
    if (shape.kind === "component") return compare(types, types[shape.component], old, now, at, called);
    const change = { path: at.join("/"), name: called.join(", "), before: words(old), after: words(now) };
    // The page asks the server what these IDs are called.
    const list = { reference: "entries", media: "media" }[shape.kind];
    return [list ? { ...change, list, before: [old ?? []].flat(), after: [now ?? []].flat() } : change];
  });
}

/** A text block by block. `text` asks the page to show which words differ. */
function compareText(old, now, path, names) {
  const { changes, moved } = compareTexts(old, now);
  const name = names.join(", ");
  return [
    ...changes.map(({ id, name: block, was, ...change }) => ({
      ...change,
      path: [...path, id].join("/"),
      name: `${name}, ${block}`,
      text: true,
      ...(was && { note: `It was a ${was} before.` }),
    })),
    ...(moved ? [{ path: `${path.join("/")}/order`, name, note: "The blocks stand in another order." }] : []),
  ];
}

function compareBlocks(types, old, now, path, names) {
  const at = (list, key) => list.find(({ _key }) => _key === key);
  const line = (block) => {
    const type = types[block._type];
    return [type?.name ?? block._type, summary(type, block)].filter(Boolean).join(": ");
  };
  const changes = [];
  for (const block of old) {
    if (!at(now, block._key)) {
      changes.push({ path: `${path.join("/")}/${block._key}`, name: names.join(", "), before: line(block), after: "" });
    }
  }
  for (const block of now) {
    const earlier = at(old, block._key);
    const here = [...path, block._key];
    if (!earlier) changes.push({ path: here.join("/"), name: names.join(", "), before: "", after: line(block) });
    else {
      const type = types[block._type];
      changes.push(...compare(types, type, earlier, block, here, [...names, type?.name ?? block._type]));
    }
  }
  const kept = (list, other) => list.filter(({ _key }) => at(other, _key));
  const order = (list) => list.map(line).join("\n");
  const [oldOrder, newOrder] = [kept(old, now), kept(now, old)];
  if (oldOrder.map(({ _key }) => _key).join() !== newOrder.map(({ _key }) => _key).join()) {
    changes.push({
      path: `${path.join("/")}/order`,
      name: `${names.join(", ")}, order`,
      before: order(oldOrder),
      after: order(newOrder),
    });
  }
  return changes;
}

/** The first text of an entry as the last part of an address. */
export const addressOf = (text) =>
  text
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 100)
    .replace(/-$/, "");
