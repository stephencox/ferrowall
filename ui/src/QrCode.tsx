// The QR code stock draws (error correction M), as an SVG: 256 pixels as `jquery.qrcode`, or
// three pixels a module as `qrcode.js`'s `createSvgTag(3)`.
import { qrModules } from "./qr";

/** The QR code `jquery.qrcode` draws: four modules of margin around the code. */
/** The modules, or none for text too long for any QR code (`code length overflow`). */
function modulesOf(text: string): boolean[][] | undefined {
  try {
    return qrModules(text);
  } catch {
    return undefined;
  }
}

/** Nothing for text too long for a QR code: `jquery.qrcode` throws there, after emptying
 * its box, and the page goes on. With `cell`, each module is that many pixels, as
 * `qrcode.js`'s `createSvgTag(cell)` draws it (26.7.11p1's password page); without it the
 * code is 256 pixels, as `jquery.qrcode` draws it. */
export function QrCode({
  text,
  label,
  cell,
}: {
  text: string;
  label: string;
  cell?: number;
}) {
  const modules = modulesOf(text);
  if (!modules) return null;
  const size = modules.length + 8;
  const pixels = cell === undefined ? 256 : size * cell;
  // The dark modules, each at its place (a place is a module's identity).
  const dark = modules.flatMap((line, row) =>
    line.flatMap((on, col) => (on ? [{ x: col + 4, y: row + 4 }] : [])),
  );
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox={`0 0 ${size} ${size}`}
      width={pixels}
      height={pixels}
      shapeRendering="crispEdges"
    >
      <rect width={size} height={size} fill="#ffffff" />
      {dark.map(({ x, y }) => (
        <rect
          key={`${y}-${x}`}
          x={x}
          y={y}
          width={1}
          height={1}
          fill="#000000"
        />
      ))}
    </svg>
  );
}
