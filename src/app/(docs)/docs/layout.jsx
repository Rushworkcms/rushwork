import { DocsShell } from "@/components/docs/docs-shell";
import { docsTree } from "@/lib/docs";

export const metadata = { title: { default: "Documentation", template: "%s · Rushwork documentation" } };

export default function DocsLayout({ children }) {
  return <DocsShell items={docsTree()}>{children}</DocsShell>;
}
