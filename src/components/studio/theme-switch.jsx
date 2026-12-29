"use client";

import { useSyncExternalStore } from "react";
import { MonitorIcon, MoonIcon, SunIcon } from "@phosphor-icons/react";
import { useTheme } from "next-themes";
import { ToggleGroup } from "radix-ui";

export const THEMES = [
  ["system", "System", MonitorIcon],
  ["dark", "Dark", MoonIcon],
  ["light", "Light", SunIcon],
];

const never = () => () => {};

export function ThemeSwitch() {
  const { theme, setTheme } = useTheme();
  // The server cannot know the choice, so nothing is marked until the browser takes over.
  const inBrowser = useSyncExternalStore(
    never,
    () => true,
    () => false,
  );

  return (
    <ToggleGroup.Root
      type="single"
      aria-label="Theme"
      value={inBrowser ? theme : ""}
      onValueChange={(value) => value && setTheme(value)}
      className="flex gap-0.5"
    >
      {THEMES.map(([value, name, Icon]) => (
        <ToggleGroup.Item
          key={value}
          value={value}
          aria-label={`${name} theme`}
          title={name}
          className="grid size-8 place-items-center rounded-md text-muted transition-colors duration-[120ms] hover:text-foreground data-[state=on]:bg-selected data-[state=on]:text-foreground max-md:size-11 pointer-coarse:size-11"
        >
          <Icon size={16} aria-hidden="true" />
        </ToggleGroup.Item>
      ))}
    </ToggleGroup.Root>
  );
}
