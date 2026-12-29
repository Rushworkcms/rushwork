const CELL = 72;
const THICK = 16;
const GAP = 6;
const HOT_ROW = 2;

/** Strands that go over and under each other. The orange one is being worked: it ends at column `stop`. */
function strands(stop, columns, rows) {
  const parts = [];
  const edge = (CELL - THICK) / 2;
  for (let row = 0; row < rows; row++) {
    const hot = row === HOT_ROW;
    const end = hot && stop < columns ? stop * CELL + edge - GAP : columns * CELL;
    let from = 0;
    for (let column = 0; column < columns; column++) {
      const crossing = column * CELL + CELL / 2;
      if ((row + column) % 2 && crossing < end) {
        parts.push([from, row * CELL + edge, crossing - THICK / 2 - GAP - from, THICK, hot]);
        from = crossing + THICK / 2 + GAP;
      }
    }
    parts.push([from, row * CELL + edge, end - from, THICK, hot]);
  }
  for (let column = 0; column < columns; column++) {
    let from = 0;
    for (let row = 0; row < rows; row++) {
      const crossing = row * CELL + CELL / 2;
      if ((row + column) % 2 === 0 && !(row === HOT_ROW && column > stop)) {
        parts.push([column * CELL + edge, from, THICK, crossing - THICK / 2 - GAP - from, false]);
        from = crossing + THICK / 2 + GAP;
      }
    }
    parts.push([column * CELL + edge, from, THICK, rows * CELL - from, false]);
  }
  return parts.filter(([, , width, height]) => width > 0 && height > 0);
}

export function Weave({ stop = 5, className }) {
  const [columns, rows] = [9, 14];
  return (
    <svg
      viewBox={`0 0 ${columns * CELL} ${rows * CELL}`}
      width="100%"
      fill="currentColor"
      aria-hidden="true"
      className={className}
    >
      {strands(stop, columns, rows).map(([x, y, width, height, hot]) => (
        <rect
          key={`${x} ${y} ${width}`}
          x={x}
          y={y}
          width={width}
          height={height}
          className={hot ? "fill-brand" : undefined}
        />
      ))}
    </svg>
  );
}
