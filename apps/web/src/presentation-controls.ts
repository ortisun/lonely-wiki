export type PresentationCommand = "next" | "previous" | "first" | "last" | "overview" | "fullscreen" | "close";

export type SwipePoint = Readonly<{ x: number; y: number }>;

export type SwipeContext = Readonly<{
  target?: EventTarget | null;
  hasSelection?: boolean;
  horizontalScroll?: boolean;
}>;

const INTERACTIVE = [
  "a[href]",
  "button",
  "input",
  "textarea",
  "select",
  "option",
  "audio",
  "video",
  "iframe",
  "object",
  "embed",
  "summary",
  "[contenteditable]:not([contenteditable='false'])",
  "[draggable='true']",
  "[data-presentation-interactive]",
  "[role='button']",
  "[role='link']",
  "[role='slider']",
  "[role='spinbutton']",
  "[role='textbox']",
  "[role='combobox']",
  "[role='listbox']",
  "[role='menu']",
  "[role='menuitem']",
].join(",");

const PRESENTATION_BUTTON = ".presentation-actions button, .presentation-step button, .presentation-overview button";
const BUTTON_NAVIGATION_KEYS = new Set(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"]);

function isWithin(target: EventTarget | null, selector: string): boolean {
  const closest = (target as { closest?: (selector: string) => unknown } | null)?.closest;
  return typeof closest === "function" && Boolean(closest.call(target, selector));
}

function commandFor(key: string): PresentationCommand | null {
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
    case " ":
    case "PageDown":
      return "next";
    case "ArrowLeft":
    case "ArrowUp":
    case "PageUp":
      return "previous";
    case "Home":
      return "first";
    case "End":
      return "last";
    case "o":
    case "O":
      return "overview";
    case "f":
    case "F":
      return "fullscreen";
    case "Escape":
      return "close";
    default:
      return null;
  }
}

/** Returns a presentation command without handling or changing the keyboard event. */
export function keyCommand(event: KeyboardEvent): PresentationCommand | null {
  if (
    event.defaultPrevented || event.isComposing || event.repeat ||
    event.altKey || event.ctrlKey || event.metaKey || event.shiftKey
  ) return null;

  const command = commandFor(event.key);
  if (!command) return null;
  if (!isWithin(event.target, INTERACTIVE)) return command;

  // Space activates the focused button. The presentation shortcuts still work on
  // our own controls, including the selected slide in the overview.
  if (!isWithin(event.target, PRESENTATION_BUTTON)) return null;
  return BUTTON_NAVIGATION_KEYS.has(event.key) || command === "overview" || command === "fullscreen" ? command : null;
}

/**
 * Turns one completed touch gesture into navigation. The caller supplies facts that require
 * browser state, keeping this decision deterministic and usable without touching the DOM.
 */
export function swipeCommand(start: SwipePoint, end: SwipePoint, context: SwipeContext = {}): PresentationCommand | null {
  if (context.hasSelection || context.horizontalScroll || isWithin(context.target ?? null, INTERACTIVE)) return null;
  if (![start.x, start.y, end.x, end.y].every(Number.isFinite)) return null;

  const horizontal = end.x - start.x;
  const vertical = end.y - start.y;
  if (Math.abs(horizontal) < 48 || Math.abs(horizontal) < Math.abs(vertical) * 1.5) return null;
  return horizontal < 0 ? "next" : "previous";
}
