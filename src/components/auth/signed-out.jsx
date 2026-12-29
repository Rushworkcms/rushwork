import { Logo } from "@/components/brand/logo";
import { Weave } from "@/components/brand/weave";
import { Cross } from "@/components/layout/cross";

/** Every signed-out page. `stop` moves the orange strand on, step by step. */
export function SignedOut({ site, stop = 5, children }) {
  if (site.layout === "centered") {
    return (
      <main className="relative grid min-h-dvh grid-rows-[1fr_auto_1fr]">
        <div
          aria-hidden="true"
          className="absolute inset-y-0 left-1/2 w-[calc(100%-32px)] max-w-[448px] -translate-x-1/2 border-x"
        />
        <div className="relative row-start-2 border-y">
          <div className="relative mx-auto flex w-[calc(100%-32px)] max-w-[448px] flex-col gap-7 px-5 py-8 md:p-10">
            <Cross className="-top-1.5 -left-[5px]" />
            <Cross className="-top-1.5 -right-[5px]" />
            <Cross className="-bottom-1.5 -left-[5px]" />
            <Cross className="-right-[5px] -bottom-1.5" />
            <div className="flex items-center gap-3">
              <Logo size={40} />
              <span className="text-xl font-semibold">{site.name}</span>
            </div>
            {children}
          </div>
        </div>
      </main>
    );
  }
  return (
    <main className="grid min-h-dvh max-md:grid-rows-[auto_1fr] md:grid-cols-2">
      <div className="relative flex flex-col overflow-hidden px-5 pt-5 max-md:border-b md:border-r md:px-12 md:pt-12">
        <div className="flex items-center gap-3">
          <Logo size={40} />
          <span className="text-xl font-semibold">{site.name}</span>
        </div>
        <p className="mt-3 mb-5 text-muted md:my-[124px] md:max-w-[15em] md:text-3xl md:leading-[1.2] md:font-semibold md:tracking-[-0.015em] md:text-balance md:text-foreground">
          {site.sentence}
        </p>
        <div className="relative -mx-5 overflow-hidden text-control max-md:aspect-[6/1] md:-mx-12 md:min-h-[120px] md:flex-1">
          <Weave stop={stop} className="absolute inset-x-0 top-0 h-auto max-md:-translate-y-[12.5%]" />
        </div>
      </div>
      <div className="flex flex-col px-5 py-8 md:justify-center md:p-12">
        <div className="mx-auto flex w-full max-w-[368px] flex-col gap-7 max-md:max-w-none">{children}</div>
      </div>
    </main>
  );
}
