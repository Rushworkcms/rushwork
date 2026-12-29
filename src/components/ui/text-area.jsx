/** Several lines of text. The label is always visible, and the hint stands above, so it is read before typing. */
export function TextArea({ id, label, hint, side, problem, ...props }) {
  const described = [hint && `${id}-hint`, problem && `${id}-problem`].filter(Boolean).join(" ") || undefined;
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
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
      <textarea
        id={id}
        rows={4}
        aria-describedby={described}
        aria-invalid={problem ? true : undefined}
        className="w-full resize-y rounded-md border border-transparent bg-subtle px-3 py-2.5 outline-none focus:border-control focus-visible:outline-none max-md:text-lg"
        {...props}
      />
      {problem && (
        <p id={`${id}-problem`} className="text-sm text-danger">
          {problem}
        </p>
      )}
    </div>
  );
}
