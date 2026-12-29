import "server-only";

import { cache } from "react";
import { loader } from "fumadocs-core/source";
import { pageSchema } from "fumadocs-core/source/schema";
import { defineDocs } from "fumadocs-mdx/macro";
import { z } from "zod";

import { endpointsOf, endpointId } from "@/lib/api-reference";

const docs = defineDocs({
  dir: "content/docs",
  docs: {
    // `api` names a group of the API description. Its endpoints follow the text of the page.
    schema: pageSchema.extend({ api: z.string().optional() }),
  },
});

export const source = loader(docs.toFumadocsSource(), { baseUrl: "/docs" });

/** The first page of a section has a title of its own, but in the menu it is the overview. */
const isOverview = ({ $id }) => /\/index\.mdx$/.test($id ?? "");

/** A folder is a branch, and so is every "---Name---" in a meta.json with the pages below it. */
function branches(nodes, path) {
  let group;
  return nodes.reduce((found, node) => {
    if (node.type === "separator") {
      group = { key: `${path}/${node.name}`, name: node.name, children: [] };
      return [...found, group];
    }
    const item =
      node.type === "folder"
        ? {
            key: `${path}/${node.name}`,
            name: node.name,
            children: branches([node.index, ...node.children].filter(Boolean), `${path}/${node.name}`),
          }
        : { key: node.url, name: isOverview(node) ? "Overview" : node.name, title: node.name, url: node.url };
    if (!group) return [...found, item];
    group.children.push(item);
    return found;
  }, []);
}

/** What the menu and the links around a page need, without anything that cannot go to the browser. */
export const docsTree = cache(() => branches(source.getPageTree().children, ""));

const pagesOf = (items) => items.flatMap((item) => (item.children ? pagesOf(item.children) : [item]));

export function neighbours(url) {
  const pages = pagesOf(docsTree());
  const at = pages.findIndex((page) => page.url === url);
  return { before: pages[at - 1], after: pages[at + 1] };
}

/** The branches that lead to a page, from the outside in. The page itself is not one of them. */
export function trail(url, items = docsTree()) {
  for (const { name, url: own, children } of items) {
    if (own === url) return [];
    const rest = children && trail(url, children);
    if (rest) return [{ name, url: children[0].name === "Overview" ? children[0].url : undefined }, ...rest];
  }
  return null;
}

export const headingsOf = (toc, api) => [
  ...toc.map(({ title, url, depth }) => ({ title, url, depth })),
  ...(api
    ? endpointsOf(api).map((endpoint) => ({
        title: endpoint.summary,
        url: `#${endpointId(endpoint)}`,
        depth: 2,
      }))
    : []),
];
