import { Fragment } from "react";
import { InfoIcon, WarningIcon } from "@phosphor-icons/react/ssr";

import { PermissionTable } from "@/components/docs/permission-table";
import { CopyButton } from "@/components/ui/copy-button";
import { TextLink } from "@/components/ui/text-link";

const textOf = (node) =>
  typeof node === "string"
    ? node
    : Array.isArray(node)
      ? node.map(textOf).join("")
      : textOf(node?.props?.children ?? "");

function heading(Tag, className) {
  return function Heading({ id, children }) {
    return (
      <Tag id={id} className={`group scroll-mt-20 font-semibold ${className}`}>
        {children}
        <a
          href={`#${id}`}
          aria-label={`Link to ${textOf(children)}`}
          className="ml-2 rounded-md font-normal text-muted opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
        >
          #
        </a>
      </Tag>
    );
  };
}

/** Code with a copy button. `title` is the name of a file. */
export function Code({ title, children }) {
  const text = textOf(children).replace(/\n$/, "");
  return (
    <figure className="my-5 rounded-md bg-subtle">
      <figcaption className="flex min-h-11 items-center justify-between gap-3 border-b pr-1.5 pl-4 text-sm text-muted">
        <span className="font-mono wrap-anywhere">{title ?? "Code"}</span>
        <CopyButton text={text} size="compact" variant="ghost" aria-label={`Copy ${title ?? "code"}`}>
          Copy
        </CopyButton>
      </figcaption>
      <pre tabIndex={0} className="overflow-x-auto rounded-md px-4 py-3.5 font-mono text-sm leading-[1.6]">
        {children}
      </pre>
    </figure>
  );
}

function Aside({ tone, children }) {
  const Icon = tone === "warning" ? WarningIcon : InfoIcon;
  return (
    <div role="note" className="my-5 flex gap-3 border-l-2 border-l-control py-1 pl-4">
      <Icon
        size={18}
        className={`mt-1 shrink-0 ${tone === "warning" ? "text-warning" : "text-muted"}`}
        aria-hidden="true"
      />
      <div className="min-w-0 [&>p]:my-0 [&>p+p]:mt-3">{children}</div>
    </div>
  );
}

/** Long names, such as `MEDIA_MAX_MB`, may go on in the next line after a sign, and not in the middle of a word. */
function InlineCode({ children }) {
  const parts = typeof children === "string" && !/\s/.test(children) ? children.split(/(?<=\w[_/.])(?=\w)/) : [];
  return (
    <code className="docs-code">
      {parts.length > 1
        ? parts.map((part, index) => (
            <Fragment key={index}>
              {index > 0 && <wbr />}
              {part}
            </Fragment>
          ))
        : children}
    </code>
  );
}

export const components = {
  h2: heading("h2", "mt-10 mb-3 text-xl leading-[1.3]"),
  h3: heading("h3", "mt-7 mb-2 text-lg"),
  p: (props) => <p className="my-4 text-md leading-[1.7]" {...props} />,
  ul: (props) => (
    <ul className="my-4 list-disc space-y-1.5 pl-5 text-md leading-[1.7] marker:text-control" {...props} />
  ),
  ol: (props) => <ol className="my-4 list-decimal space-y-3 pl-6 text-md leading-[1.7] marker:text-muted" {...props} />,
  a: ({ href, children }) => (
    <TextLink href={href} {...(/^https?:/.test(href) && { rel: "noreferrer" })}>
      {children}
    </TextLink>
  ),
  code: InlineCode,
  pre: Code,
  strong: (props) => <strong className="font-semibold" {...props} />,
  hr: () => <hr className="my-8" />,
  table: (props) => (
    <div className="my-5 overflow-x-auto" tabIndex={0} role="group" aria-label="Table">
      <table className="w-full border-collapse text-left" {...props} />
    </div>
  ),
  th: ({ children }) => <th className="border-b py-2 pr-6 text-sm font-normal text-muted">{children}</th>,
  td: ({ children }) => <td className="border-b py-2.5 pr-6 align-top">{children}</td>,
  Note: (props) => <Aside {...props} />,
  Warning: (props) => <Aside tone="warning" {...props} />,
  PermissionTable,
};
