import { CopyButton } from "@/components/ui/copy-button";

/** A value that people need letter by letter, with a button that copies it, or `copied` when that is only a part of it. */
export function CopyRow({ name, text, value, copied = value }) {
  return (
    <div className="flex flex-col gap-2.5">
      <div>
        <h3 className="font-medium">{name}</h3>
        {text && <p className="text-muted">{text}</p>}
      </div>
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-md bg-subtle py-1.5 pr-1.5 pl-3">
        <code className="min-w-0 flex-[1_1_220px] font-mono text-sm break-all">{value}</code>
        <CopyButton text={copied} size="compact" aria-label={`Copy ${name.toLowerCase()}`}>
          Copy
        </CopyButton>
      </div>
    </div>
  );
}
