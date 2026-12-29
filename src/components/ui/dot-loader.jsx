const DELAYS = [
  "",
  "[animation-delay:120ms]",
  "[animation-delay:240ms]",
  "[animation-delay:120ms]",
  "[animation-delay:240ms]",
  "[animation-delay:360ms]",
  "[animation-delay:240ms]",
  "[animation-delay:360ms]",
  "[animation-delay:480ms]",
];

/** Always next to text that says what is happening. */
export function DotLoader() {
  return (
    <span aria-hidden="true" className="grid grid-cols-[repeat(3,3px)] gap-0.5">
      {DELAYS.map((delay, index) => (
        <span key={index} className={`size-[3px] animate-dot bg-current ${delay}`} />
      ))}
    </span>
  );
}
