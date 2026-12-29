import { State } from "@/components/layout/state";

/** The same frame for a page without the shell. */
export function Message(props) {
  return (
    <main className="flex min-h-dvh flex-col">
      <State {...props} />
    </main>
  );
}
