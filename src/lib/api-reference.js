import api from "../../content/openapi.json";

const METHODS = ["get", "post", "put", "patch", "delete"];

/** The endpoints of one group, in the order of the server. */
export const endpointsOf = (group) =>
  Object.entries(api.paths).flatMap(([path, methods]) =>
    METHODS.filter((method) => methods[method]?.tags.includes(group)).map((method) => {
      const { summary, ...endpoint } = methods[method];
      return { ...endpoint, summary: summary.replace(/\.$/, ""), method: method.toUpperCase(), path };
    }),
  );

export const endpointId = ({ method, path }) =>
  `${method}-${path}`
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/-$/, "");

export const read = (schema) => (schema?.$ref ? api.components.schemas[schema.$ref.split("/").at(-1)] : schema);

function typeOf(schema) {
  const known = schema?.$ref ? read(schema) : schema;
  if (!known) return "nothing";
  const either = known.oneOf ?? known.anyOf;
  if (either) {
    const names = either.map(typeOf);
    return [...new Set(names)].join(" or ");
  }
  if (known.enum) return known.enum.map((value) => JSON.stringify(value)).join(" or ");
  if (known.type === "array") return typeOf(known.items) === "object" ? "list" : `list of ${typeOf(known.items)}`;
  const types = [known.type ?? "object"].flat();
  return types
    .map((type) => (type === "string" && known.format ? `text (${known.format})` : (WORDS[type] ?? type)))
    .join(" or ");
}
const WORDS = { string: "text", integer: "whole number", number: "number", boolean: "true or false", null: "null" };

/** The fields of an object, one level deep into lists. */
export function fieldsOf(schema) {
  const known = read(schema);
  if (!known) return [];
  if (known.type === "array") return fieldsOf(known.items);
  if (known.oneOf || known.anyOf || known.allOf) return (known.oneOf ?? known.anyOf ?? known.allOf).flatMap(fieldsOf);
  return Object.entries(known.properties ?? {}).map(([name, field]) => ({
    name,
    type: typeOf(field),
    needed: known.required?.includes(name) ?? false,
    text: field.description ?? (field.$ref && read(field).description),
    inside: field.type === "array" || field.$ref ? fieldsOf(field.type === "array" ? field.items : field) : [],
  }));
}

export const bodyOf = (part) => part?.content?.["application/json"]?.schema;
export const answersOf = ({ responses }) =>
  Object.entries(responses).map(([status, answer]) => ({ status, text: answer.description, schema: bodyOf(answer) }));

/** For the search. */
export const wordsOf = (group) =>
  endpointsOf(group).map((endpoint) => ({
    heading: endpointId(endpoint),
    content: `${endpoint.method} ${endpoint.path}. ${endpoint.summary}. ${endpoint.description ?? ""}`,
  }));
