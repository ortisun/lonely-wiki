// The icons of the wiki, drawn for it on a grid of 16: square ends and sharp corners, as the
// mark of the product. An icon is decoration beside its words; a button of an icon alone
// carries its name in `aria-label`.
import type { Kind } from "@lonely-wiki/core/kinds";


const PATHS = {
  study: "M1 5.5 8 2l7 3.5L8 9z M3.5 7v4Q8 14.5 12.5 11V7M15 6v5",
  present: "M1.5 2.5h13v9h-13z M8 12v2.5 M5 14.5h6 M7 5.5l2.5 1.5L7 8.5z",
  expandWidth: "M1 2v12M15 2v12M4 8h8M6.5 5.5 4 8l2.5 2.5M9.5 5.5 12 8l-2.5 2.5",
  collapseWidth: "M5 2v12M11 2v12M1 5.5 3.5 8 1 10.5M15 5.5 12.5 8l2.5 2.5",
  fullscreen: "M2 6V2h4 M10 2h4v4 M14 10v4h-4 M6 14H2v-4",
  shrink: "M2 6h4V2 M10 2v4h4 M14 10h-4v4 M6 14v-4H2",
  previous: "M14 8H2m5-5L2 8l5 5",
  next: "M2 8h12M9 3l5 5-5 5",
  spark: "M7 2.5Q7.6 8 13 9Q7.6 9.6 7 15Q6.3 9.6 1 9Q6.3 8 7 2.5Z M12.5 1v4M10.5 3h4",
  shortcuts: "M2.25 2.25h4v4h-4z M9.75 2.25h4v4h-4z M2.25 9.75h4v4h-4z M9.75 9.75h4v4h-4z",
  library: "M2 2.5h3v11H2z M8 2.5v11 M10.5 3l3.2 10.1",
  admin: "M8 1.5l6 2.2v4c0 3-3 5.5-6 6.8C5 13.2 2 10.7 2 7.7v-4z M5.5 7.6l1.8 1.8 3.3-3.3",
  alert: "M15 8A7 7 0 1 1 1 8a7 7 0 0 1 14 0ZM8 4.4v4.1M8 11.2v.2",
  more: "M2.5 8h.5 M7.75 8h.5 M13 8h.5",
  calendar: "M2 3.5h12V14H2z M5 2v3 M11 2v3 M2 7h12 M5 10h1 M9 10h1",
  person: "M11 5a3 3 0 1 1-6 0 3 3 0 0 1 6 0ZM2.5 14v-1a5.5 4 0 0 1 11 0v1",
  image: "M2 2.5h12v11H2z M2 11l3-3 2 2 3.5-4 3.5 4 M5 5.5h.3",
  eye: "M1 8Q8-2 15 8Q8 18 1 8Z M10 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
  eyeOff: "M2 2l12 12 M5 4Q10 1 15 8L13 10 M3 6L1 8Q6 15 11 12",
  folder: "M1.5 3h5l2 2h6v8h-13z",
  upload: "M8 11V2 M4.5 5.5L8 2l3.5 3.5 M2 10v4h12v-4",
  assistant: "M2 2.5h12v9H8l-4 2.5v-2.5H2z M5 6h6 M5 8.5h3",
  search: "M11.25 7a4.25 4.25 0 1 1-8.5 0 4.25 4.25 0 0 1 8.5 0z M10.2 10.2l3.3 3.3",
  recent: "M13.75 8a5.75 5.75 0 1 1-11.5 0 5.75 5.75 0 0 1 11.5 0z M8 4.75V8l2.25 1.5",
  review: "M2.75 3.25h10.5v9.5H2.75z M5.5 8.1l1.7 1.7 3.3-3.6",
  graph: "M5.75 4a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0z M13.75 5.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0z M5.5 10.25h3.5v3.5H5.5z M5.7 4.35l4.6.85 M4.6 5.65l1.9 4.6 M11 7l-2.6 3.25",
  upkeep: "M2.75 4.25h1.5 M2.75 8h1.5 M2.75 11.75h1.5 M6.75 4.25h6.5 M6.75 8h6.5 M6.75 11.75h6.5",
  files: "M5 13V3.75 M2.5 6.25L5 3.75l2.5 2.5 M11 3v9.25 M8.5 9.75l2.5 2.5 2.5-2.5",
  access: "M7.75 10.75a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z M7 9l5.75-5.75 M10.25 5.75L12 7.5",
  plus: "M8 3.25v9.5 M3.25 8h9.5",
  minus: "M3.25 8h9.5",
  fit: "M2.75 6V2.75H6 M10 2.75h3.25V6 M13.25 10v3.25H10 M6 13.25H2.75V10",
  chevron: "M6 3.75L10.25 8 6 12.25",
  sun: "M10.75 8a2.75 2.75 0 1 1-5.5 0 2.75 2.75 0 0 1 5.5 0z M8 1.5v1.75 M8 12.75v1.75 M1.5 8h1.75 M12.75 8h1.75 M3.4 3.4l1.25 1.25 M11.35 11.35l1.25 1.25 M3.4 12.6l1.25-1.25 M11.35 4.65L12.6 3.4",
  moon: "M13.25 9.6A5.6 5.6 0 1 1 6.4 2.75a4.5 4.5 0 0 0 6.85 6.85z",
  leave: "M6.5 2.75H3.25v10.5H6.5 M7 8h6 M10.75 5.5L13.25 8l-2.5 2.5",
  enter: "M9.5 2.75h3.25v10.5H9.5 M3 8h6 M6.75 5.5L9.25 8l-2.5 2.5",
  edit: "M3 13l.6-2.9 7.3-7.3 2.3 2.3-7.3 7.3z M9.4 4.3l2.3 2.3",
  history: "M3.1 8a4.9 4.9 0 1 0 1.55-3.55 M2.75 2.5v2.75H5.5 M8 5.5V8l1.75 1.25",
  move: "M2.75 8h10 M9.75 5L12.75 8l-3 3",
  trash: "M3.25 4.5h9.5 M6.25 4.5V2.75h3.5V4.5 M4.5 4.5l.5 8.75h6l.5-8.75",
  close: "M3.75 3.75l8.5 8.5 M12.25 3.75l-8.5 8.5",
  menu: "M2.5 4.5h11 M2.5 8h11 M2.5 11.5h11",
  open: "M6.5 3.25H3.25v9.5h9.5V9.5 M9 3.25h3.75V7 M12.5 3.5l-5 5",
  bell: "M4.25 11V7.25a3.75 3.75 0 0 1 7.5 0V11l1.25 1.5H3z M6.75 14h2.5",
  highlight: "M9.75 2.75l3.5 3.5-5.5 5.5H4.25v-3.5z M2.5 14h11",
  note: "M3.25 2.75h9.5v6.5l-3.5 3.5h-6z M9.25 12.75v-3.5h3.5",
  comment: "M2.75 3.25h10.5v7.5H8l-3 2.5v-2.5H2.75z",
  file: "M3.75 2.25h5.5l3 3v8.5h-8.5z M9.25 2.25v3h3",
  download: "M8 2.75v7.5 M5 7.5l3 3 3-3 M3 13.25h10",
  print: "M4.75 5.75v-3h6.5v3 M4.75 11.25h-2v-5.5h10.5v5.5h-2 M4.75 9.25h6.5v4h-6.5z",
  attach: "M12.6 7.4l-4.9 4.9a2.6 2.6 0 0 1-3.7-3.7l5.3-5.3a1.75 1.75 0 0 1 2.5 2.5L6.6 11a.9.9 0 0 1-1.25-1.25L9.9 5.2",
  star: "M8 2.65l1.47 3.73 4 .24-3.09 2.55 1 3.88L8 10.9l-3.38 2.15 1-3.88-3.09-2.55 4-.24z",
  settings: "M2.75 5h3.5 M10.25 5h3 M2.75 11h2 M9.25 11h4 M6.75 3.25h3.5v3.5h-3.5z M5.25 9.25h3.5v3.5h-3.5z",
  lock: "M3.75 7.25h8.5v6h-8.5z M5.5 7.25V5.25a2.5 2.5 0 0 1 5 0v2",
  up: "M8 12.75v-9.5 M4.25 7L8 3.25 11.75 7",
  down: "M8 3.25v9.5 M4.25 9L8 12.75 11.75 9",
  // The toolbar of a page.
  bold: "M4.75 2.75h4a2.5 2.5 0 0 1 0 5h-4z M4.75 7.75h4.75a2.75 2.75 0 0 1 0 5.5H4.75z",
  italic: "M6.75 2.75h5 M4.25 13.25h5 M9.5 2.75l-3 10.5",
  strike: "M11.25 5a3 2.25 0 0 0-3.25-2.25C6.2 2.75 5 3.7 5 5c0 .8.4 1.4 1.1 1.9 M4.75 11c.2 1.3 1.4 2.25 3.25 2.25 1.9 0 3.25-1 3.25-2.4 0-.5-.15-.95-.45-1.3 M2.5 8h11",
  heading: "M3.75 3v10 M12.25 3v10 M3.75 8h8.5",
  bullets: "M2.75 4.25h.5 M2.75 8h.5 M2.75 11.75h.5 M6.5 4.25h6.75 M6.5 8h6.75 M6.5 11.75h6.75",
  numbers: "M2.5 3.6l1.25-.85v3.5 M2.4 9.75h1.9l-1.9 2.75h1.9 M7 4.5h6.25 M7 11.25h6.25",
  task: "M2.75 4.75h6.5v6.5h-6.5z M4.6 8.1l1.15 1.15 1.9-2.3 M11.75 8h1.75",
  quote: "M3.25 3v10 M6.5 4.75h6.75 M6.5 8h6.75 M6.5 11.25h4.25",
  code: "M5.75 4.5L2.25 8l3.5 3.5 M10.25 4.5l3.5 3.5-3.5 3.5",
  link: "M6.9 9.1a2.6 2.6 0 0 0 3.65 0l2-2a2.6 2.6 0 0 0-3.65-3.65l-.85.85 M9.1 6.9a2.6 2.6 0 0 0-3.65 0l-2 2a2.6 2.6 0 0 0 3.65 3.65l.85-.85",
  table: "M2.75 3.25h10.5v9.5H2.75z M2.75 6.5h10.5 M8 3.25v9.5",
  rule: "M5.5 4h5 M2.25 8h11.5 M5.5 12h5",
  check: "M3.25 8.5l3 3 6.5-7.25",
} as const;

export type IconName = keyof typeof PATHS;

/** `filled` draws the shape solid: a state that is on, told by the shape and not by a color. */
export function Icon({ name, size = 16, filled = false }: { name: IconName; size?: number; filled?: boolean }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 16 16" fill={filled ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

/** The mark of a kind: a circle is a page and a square is a diagram, in the list, the graph and the mark of the wiki. */
export function KindMark({ kind }: { kind: Kind }) {
  return (
    <svg className={`kind-mark ${kind === "page" ? "of-page" : "of-diagram"}`} width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
      {kind === "page" ? <circle cx="5" cy="5" r="3.25" /> : <rect x="1.5" y="1.5" width="7" height="7" />}
    </svg>
  );
}

/** The mark of the wiki: a page and a diagram, linked. */
export function Mark({ size = 22 }: { size?: number }) {
  return (
    <svg className="mark" width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
      <path d="M8 8v16h16" fill="none" stroke="currentColor" strokeWidth="3" />
      <circle cx="8" cy="8" r="4.5" fill="currentColor" />
      <rect x="20" y="20" width="8" height="8" fill="currentColor" />
    </svg>
  );
}
