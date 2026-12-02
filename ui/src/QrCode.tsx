// The QR code `jquery.qrcode` draws (error correction H, 256 pixels), as an SVG.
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
 * its box, and the page goes on. */
export function QrCode({ text, label }: { text: string; label: string }) {
  const modules = modulesOf(text);
  if (!modules) return null;
  const size = modules.length + 8;
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox={`0 0 ${size} ${size}`}
      width={256}
      height={256}
      shapeRendering="crispEdges"
    >
      <rect width={size} height={size} fill="#ffffff" />
      {modules.flatMap((line, row) =>
        line.map((dark, col) =>
          dark ? (
            <rect
              key={`${row}-${col}`}
              x={col + 4}
              y={row + 4}
              width={1}
              height={1}
              fill="#000000"
            />
          ) : null,
        ),
      )}
    </svg>
  );
}
