"use client";

import Link from "next/link";
import { AlignCenterHorizontalIcon, ArrowsOutLineHorizontalIcon, SignOutIcon } from "@phosphor-icons/react";
import { useTheme } from "next-themes";
import { DropdownMenu } from "radix-ui";

import { THEMES, ThemeSwitch } from "@/components/studio/theme-switch";
import { DotLoader } from "@/components/ui/dot-loader";
import { cn } from "@/lib/cn";
import { useSignOut } from "@/lib/sign-out";

function Initial({ name }) {
  return (
    <span
      aria-hidden="true"
      className="grid size-7 shrink-0 place-items-center rounded-md bg-selected text-sm font-medium"
    >
      {[...name][0]}
    </span>
  );
}

function SignOutWords({ state }) {
  return (
    <>
      <span>
        {state === "leaving" ? "Signing out..." : "Sign out"}
        {state === "failed" && <span className="block text-sm text-danger">This did not work. Try again.</span>}
      </span>
      {state === "leaving" ? <DotLoader /> : <SignOutIcon size={16} aria-hidden="true" />}
    </>
  );
}

const ROW =
  "flex min-h-10 w-full items-center justify-between gap-2 rounded-md px-2 text-left max-md:min-h-11 pointer-coarse:min-h-11";

const LAYOUTS = [
  ["centered", "Centered layout", AlignCenterHorizontalIcon],
  ["wide", "Wide layout", ArrowsOutLineHorizontalIcon],
];

/** One row of the menu. `options` are `[value, name, icon]`. It stays open, so the effect can be seen before it closes. */
function IconRow({ label, value, options, onChange }) {
  return (
    <div className="flex items-center justify-between py-0.5 pr-1 pl-2">
      <span aria-hidden="true">{label}</span>
      <DropdownMenu.RadioGroup aria-label={label} value={value} onValueChange={onChange} className="flex gap-0.5">
        {options.map(([option, name, Icon]) => (
          <DropdownMenu.RadioItem
            key={option}
            value={option}
            aria-label={name}
            title={name}
            onSelect={(event) => event.preventDefault()}
            className="grid size-8 place-items-center rounded-md text-muted outline-none focus-visible:outline-2 data-highlighted:text-foreground data-[state=checked]:bg-selected data-[state=checked]:text-foreground pointer-coarse:size-11"
          >
            <Icon size={16} aria-hidden="true" />
          </DropdownMenu.RadioItem>
        ))}
      </DropdownMenu.RadioGroup>
    </div>
  );
}

/** At the bottom of the sidebar. It opens upwards and stays inside the sidebar, so screen readers know where it belongs. */
export function AccountMenu({ person, narrow, layout, onLayout }) {
  const [state, signOut] = useSignOut();
  const { theme, setTheme } = useTheme();
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger
        className={cn(
          "flex min-h-13 w-full items-center gap-3 rounded-md text-left hover:bg-subtle data-[state=open]:bg-subtle",
          narrow ? "justify-center" : "px-1.5",
        )}
      >
        <Initial name={person.name} />
        <span className="sr-only">Account menu,</span>
        <span className={narrow ? "sr-only" : "min-w-0"}>
          <span className="block truncate font-medium">{person.name}</span>
          <span className="block truncate text-sm text-muted">{person.email}</span>
        </span>
      </DropdownMenu.Trigger>

      <DropdownMenu.Content
        side="top"
        align="start"
        sideOffset={4}
        className="z-10 w-56 rounded-md border bg-subtle p-1 outline-none"
      >
        <DropdownMenu.Item asChild>
          <Link href="/account/profile" className={cn(ROW, "outline-none data-highlighted:bg-selected")}>
            Your account
          </Link>
        </DropdownMenu.Item>
        <DropdownMenu.Item asChild>
          <Link href="/docs" className={cn(ROW, "outline-none data-highlighted:bg-selected")}>
            Documentation
          </Link>
        </DropdownMenu.Item>
        <IconRow
          label="Theme"
          value={theme}
          options={THEMES.map(([value, name, Icon]) => [value, `${name} theme`, Icon])}
          onChange={setTheme}
        />
        <IconRow label="Layout" value={layout} options={LAYOUTS} onChange={onLayout} />
        <DropdownMenu.Separator className="-mx-1 my-1 h-px bg-line" />
        <DropdownMenu.Item
          onSelect={(event) => {
            event.preventDefault();
            signOut();
          }}
          className={cn(ROW, "outline-none data-highlighted:bg-selected")}
        >
          <SignOutWords state={state} />
        </DropdownMenu.Item>
      </DropdownMenu.Content>
    </DropdownMenu.Root>
  );
}

/** The same in the phone menu, without a second menu to open. */
export function AccountRows({ person, onChoose }) {
  const [state, signOut] = useSignOut();
  return (
    <>
      <div className="flex items-center gap-3 px-[7px] py-2">
        <Initial name={person.name} />
        <span className="min-w-0">
          <span className="block truncate font-medium">{person.name}</span>
          <span className="block truncate text-sm text-muted">{person.email}</span>
        </span>
      </div>
      <Link
        href="/account/profile"
        onClick={onChoose}
        className={cn(ROW, "px-[11px] text-muted hover:bg-subtle hover:text-foreground")}
      >
        Your account
      </Link>
      <Link
        href="/docs"
        onClick={onChoose}
        className={cn(ROW, "px-[11px] text-muted hover:bg-subtle hover:text-foreground")}
      >
        Documentation
      </Link>
      <div className="flex items-center justify-between pl-[11px]">
        <span className="text-muted">Theme</span>
        <ThemeSwitch />
      </div>
      <button
        type="button"
        onClick={signOut}
        className={cn(ROW, "px-[11px] text-muted hover:bg-subtle hover:text-foreground")}
      >
        <SignOutWords state={state} />
      </button>
    </>
  );
}
