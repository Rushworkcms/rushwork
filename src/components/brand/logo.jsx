const STRANDS = [
  "M47.5 22H48A10 10 0 0 1 48 42H27.5",
  "M16.5 42H16A10 10 0 0 1 16 22H36.5",
  "M22 27.5V48A10 10 0 0 0 42 48V47.5",
  "M42 36.5V16A10 10 0 0 0 22 16V16.5",
];

export function Logo({ size = 28 }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-hidden="true" className="shrink-0">
      <g transform="rotate(45 32 32)" fill="none" stroke="currentColor" strokeWidth="6">
        {STRANDS.map((path) => (
          <path key={path} d={path} />
        ))}
      </g>
    </svg>
  );
}
