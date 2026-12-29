import { defineConfig } from "fumadocs-mdx/config";

import { quietCode } from "./src/lib/docs-code.mjs";

export default defineConfig({
  mdxOptions: {
    // Its highlighter writes colors as inline styles, which the page policy refuses.
    rehypeCodeOptions: false,
    rehypePlugins: (plugins) => [quietCode, ...plugins],
  },
});
