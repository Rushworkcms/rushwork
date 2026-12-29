import { Logo } from "@/components/brand/logo";
import { Cross } from "@/components/layout/cross";

/** A whole page that has nothing to list: why, and the one next step. Stands in the content area of the shell. */
export function State({ title, text, children }) {
  return (
    <div className="relative grid flex-1 grid-rows-[1fr_auto_1fr]">
      <div
        aria-hidden="true"
        className="absolute inset-y-0 left-1/2 w-[calc(100%-32px)] max-w-[448px] -translate-x-1/2 border-x"
      />
      <div className="relative row-start-2 border-y">
        <div className="relative mx-auto flex w-[calc(100%-32px)] max-w-[448px] flex-col items-start gap-5 p-5 md:p-10">
          <Cross className="-top-1.5 -left-[5px]" />
          <Cross className="-top-1.5 -right-[5px]" />
          <Cross className="-bottom-1.5 -left-[5px]" />
          <Cross className="-right-[5px] -bottom-1.5" />
          <Logo size={52} />
          <div className="flex flex-col gap-1.5">
            <h1 className="text-2xl leading-[1.2] font-semibold tracking-[-0.01em] wrap-anywhere">{title}</h1>
            <p className="text-muted">{text}</p>
          </div>
          {children && <div className="flex flex-wrap gap-3">{children}</div>}
        </div>
      </div>
    </div>
  );
}
