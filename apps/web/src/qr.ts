// The QR code of the second factor, as the screens draw it. The server answers its rows, each
// a text of `1` for a dark module and `0` for a light one, and here they become one SVG path.

/** How many light modules a camera needs around the code to find it. */
const QUIET = 4;

/** The side of the drawing in modules, with the quiet zone, and a path with one rectangle for each run of dark modules. */
export function qrPath(rows: readonly string[]): { size: number; path: string } {
  const path = rows.map((row, y) => [...row.matchAll(/1+/g)].map((run) => `M${run.index + QUIET} ${y + QUIET}h${run[0].length}v1h-${run[0].length}z`).join("")).join("");
  return { size: rows.length + 2 * QUIET, path };
}

/** A key cut in groups of four characters, which is how someone reads it to type it. */
export const groups = (key: string): string[] => key.match(/.{1,4}/g) ?? [];
