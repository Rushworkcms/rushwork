"use client";

import { useState } from "react";
import { XCircleIcon } from "@phosphor-icons/react";

import { cn } from "@/lib/cn";

const INPUT =
  "h-11 w-full rounded-md border border-transparent bg-subtle px-3 outline-none placeholder:text-muted focus:border-control focus-visible:outline-none max-md:text-lg";

/** The label is always visible. The hint stands above the input, so it is read before typing. */
export function Field({ label, hideLabel, name, id = name, problem, hint, side, className, children, ...props }) {
  const described = [hint && `${id}-hint`, problem && `${id}-problem`].filter(Boolean).join(" ") || undefined;
  return (
    <div className="flex w-full flex-col gap-2">
      <div className={cn("flex items-baseline justify-between gap-3", hideLabel && "sr-only")}>
        <label htmlFor={id} className="font-medium">
          {label}
        </label>
        {side}
      </div>
      {hint && (
        <p id={`${id}-hint`} className="text-sm text-muted">
          {hint}
        </p>
      )}
      <div className="relative">
        <input
          id={id}
          name={name}
          autoComplete="off"
          aria-describedby={described}
          aria-invalid={problem ? true : undefined}
          className={cn(INPUT, className)}
          {...props}
        />
        {children}
      </div>
      {problem && (
        <p id={`${id}-problem`} className="flex items-start gap-1.5 text-sm">
          <XCircleIcon size={16} className="mt-0.5 shrink-0 text-danger" aria-hidden="true" />
          {problem}
        </p>
      )}
    </div>
  );
}

export const PASSWORD_HINT = "At least 15 characters. A few unrelated words work well.";

/** Pass `isNew` for a password that is being chosen. Password managers then offer to create one. */
export function PasswordField({ label, isNew = false, ...props }) {
  const [shown, setShown] = useState(false);
  return (
    <Field
      label={label}
      type={shown ? "text" : "password"}
      autoComplete={isNew ? "new-password" : "current-password"}
      hint={isNew ? PASSWORD_HINT : undefined}
      spellCheck={false}
      autoCapitalize="none"
      className="pr-19"
      {...props}
    >
      <button
        type="button"
        aria-label={`Show ${label.toLowerCase()}`}
        aria-pressed={shown}
        onClick={() => setShown(!shown)}
        className="absolute top-0 right-0 h-11 rounded-md px-3 text-sm font-medium text-muted hover:text-foreground"
      >
        {shown ? "Hide" : "Show"}
      </button>
    </Field>
  );
}

/** Six digits from an authenticator app. One field, so pasting and filling in by the browser work. */
export function CodeField(props) {
  return (
    <Field
      label="6-digit code"
      name="code"
      autoComplete="one-time-code"
      inputMode="numeric"
      className="font-mono text-xl tracking-[0.24em] max-md:text-xl"
      onChange={(event) => {
        // Apps show "123 456". The space must not cut off the last digit.
        const digits = event.target.value.replace(/\D/g, "").slice(0, 6);
        if (digits !== event.target.value) event.target.value = digits;
      }}
      onFocus={(event) => event.target.select()}
      {...props}
    />
  );
}

export const sixDigits = ({ code }) => (code.length === 6 ? undefined : { name: "code", text: "Type all 6 digits." });

export const WRONG_CODE = {
  name: "code",
  text: "This code is not right. Codes change every 30 seconds, so type the one shown now.",
};

export function RecoveryCodeField(props) {
  return (
    <Field
      label="Recovery code"
      name="code"
      placeholder="XXXX-XXXX-XXXX-XXXX-XXXX-XXXX"
      spellCheck={false}
      autoCapitalize="characters"
      className="font-mono"
      {...props}
    />
  );
}

export const someCode = ({ code }) => (code.trim() ? undefined : { name: "code", text: "Type one of your codes." });

export const WRONG_RECOVERY_CODE = {
  name: "code",
  text: "This code is not right, or it was used before. Check each letter or take the next one.",
};
