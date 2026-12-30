import "server-only";

import { answersOf, endpointsOf } from "@/lib/api-reference";

const ROOT = "/delivery/v1";
/** Short names in the order of the page. An address that the server gets later comes last, with its own words. */
const NAMES = {
  "/content/{type}": ["entries", "Many entries"],
  "/content/{type}/{entry}": ["entry", "One entry"],
  "/single/{type}": ["single", "A single page"],
  "/media/{id}": ["file", "One file"],
  "/site": ["site", "Website defaults"],
  "/languages": ["languages", "Languages"],
  "/key": ["key", "The key itself"],
};
/** For answers that mean the same everywhere. */
const ANSWERS = {
  401: "The key is wrong, revoked or ended",
  403: "The key does not work from this website or network",
  422: "A parameter is wrong",
  429: "Too many requests in this minute",
};
const ORDER = ["type", "entry", "id", "language", "fields", "sort", "page", "per_page", "include"];

const place = (list, item) => (list.includes(item) ? list.indexOf(item) : list.length);

/** Everything that the delivery API can read, from the description of the server. */
export function explorerAddresses() {
  const known = Object.keys(NAMES);
  return endpointsOf("Delivery")
    .filter(({ method }) => method === "GET")
    .map((endpoint) => {
      const path = endpoint.path.replace(ROOT, "");
      const [id, name] = NAMES[path] ?? [path.replace(/[^a-z]+/g, "-").replace(/^-|-$/g, ""), endpoint.summary];
      return {
        ...{ id, name, path },
        text: endpoint.summary,
        parameters: (endpoint.parameters ?? [])
          .map(({ name, in: where, required, schema }) => ({
            ...{ name, where, required },
            least: schema?.minimum,
            most: schema?.maximum,
            usual: schema?.default,
          }))
          .sort((a, b) => place(ORDER, a.name) - place(ORDER, b.name)),
        // Nothing is kept here between two requests, so "the same as before" never comes.
        answers: answersOf(endpoint)
          .filter(({ status }) => status !== "304")
          .map(({ status, text }) => [status, ANSWERS[status] ?? text]),
      };
    })
    .sort((a, b) => place(known, a.path) - place(known, b.path));
}
