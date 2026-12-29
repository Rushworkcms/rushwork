/** Pairs of a name and a value, as `[name, value]`. `narrow` is for a side column. */
export function Facts({ rows, narrow = false }) {
  return (
    <dl
      className={`grid gap-x-6 gap-y-2.5 ${narrow ? "sm:grid-cols-[72px_minmax(0,1fr)]" : "sm:grid-cols-[140px_minmax(0,1fr)]"}`}
    >
      {rows.map(([name, value]) => (
        <div key={name} className="contents max-sm:block">
          <dt className="text-muted">{name}</dt>
          <dd className="min-w-0 wrap-anywhere">{value}</dd>
        </div>
      ))}
    </dl>
  );
}
