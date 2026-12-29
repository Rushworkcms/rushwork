/** A checkbox with its meaning beside it. The whole row can be clicked. */
export function CheckRow({ name, value, label, detail, why, ...props }) {
  return (
    <label className="flex min-h-11 items-start gap-3 py-2 has-disabled:text-muted">
      <input
        type="checkbox"
        name={name}
        value={value}
        className="mt-0.5 size-4 shrink-0 accent-foreground"
        {...props}
      />
      <span className="min-w-0">
        <span className="block font-medium">{label}</span>
        {detail && <span className="block font-mono text-sm break-all text-muted">{detail}</span>}
        {why && <span className="block text-sm text-muted">{why}</span>}
      </span>
    </label>
  );
}
