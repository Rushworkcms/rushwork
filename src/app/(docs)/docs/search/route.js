import { createFromSource } from "fumadocs-core/search/server";

import { endpointId, endpointsOf, wordsOf } from "@/lib/api-reference";
import { source } from "@/lib/docs";
import { plainWords } from "@/lib/docs-words";

export const { GET } = createFromSource(source, {
  async buildIndex(page) {
    const { title, description, api } = page.data;
    const own = await page.data.structuredData();
    const added = api
      ? {
          headings: endpointsOf(api).map((endpoint) => ({ id: endpointId(endpoint), content: endpoint.summary })),
          contents: wordsOf(api),
        }
      : { headings: [], contents: [] };
    return {
      id: page.url,
      url: page.url,
      title,
      description,
      structuredData: {
        headings: [...own.headings, ...added.headings],
        contents: [...own.contents, ...added.contents].map((part) => ({ ...part, content: plainWords(part.content) })),
      },
    };
  },
});
