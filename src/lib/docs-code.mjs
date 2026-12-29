/** Comments step back and texts get one color. Everything else stays in the color of the page. */
const PARTS = /("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`)|((?:^|(?<=\s))(?:#|\/\/).*$)/gm;

function split(text) {
  const nodes = [];
  let end = 0;
  for (const match of text.matchAll(PARTS)) {
    nodes.push({ type: "text", value: text.slice(end, match.index) });
    const className = [match[1] ? "code-text" : "code-comment"];
    nodes.push({
      type: "element",
      tagName: "span",
      properties: { className },
      children: [{ type: "text", value: match[0] }],
    });
    end = match.index + match[0].length;
  }
  return [...nodes, { type: "text", value: text.slice(end) }];
}

const isCode = (node) => node.tagName === "pre" && node.children[0]?.tagName === "code";

export const quietCode = () => (tree) => {
  (function walk(node) {
    if (!isCode(node)) return node.children?.forEach(walk);
    const [code] = node.children;
    const title = /title="([^"]+)"/.exec(code.data?.meta ?? "")?.[1];
    if (title) node.properties = { ...node.properties, title };
    const plain = code.properties?.className?.includes("language-text");
    const text = code.children.map(({ value }) => value).join("");
    code.children = plain ? [{ type: "text", value: text }] : split(text);
  })(tree);
};
