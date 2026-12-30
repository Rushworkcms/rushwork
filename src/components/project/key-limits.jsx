import { Field } from "@/components/ui/field";
import { FormField } from "@/components/ui/form";
import { TextArea } from "@/components/ui/text-area";
import { limitHint, usualPerMinute } from "@/lib/key-limits";

/** What a key may do at most. Only secret keys have networks, because a public one comes from every visitor. `most` is the limit of the project. */
export function KeyLimitFields({ kind, most, perMinute = usualPerMinute(most), networks = [] }) {
  return (
    <div className="flex w-full max-w-[480px] flex-col gap-5">
      <FormField
        as={Field}
        label="Requests a minute"
        name="per_minute"
        hint={limitHint(most)}
        inputMode="numeric"
        defaultValue={perMinute}
      />
      {kind === "secret" && (
        <FormField
          as={TextArea}
          id="networks"
          name="networks"
          label="Allowed networks, optional"
          hint="One address or network in each line, at most 20, such as 203.0.113.7 or 203.0.113.0/24. Empty means every address."
          rows={3}
          spellCheck={false}
          defaultValue={networks.join("\n")}
        />
      )}
    </div>
  );
}
