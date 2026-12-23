// The day by which someone reads a page again, in its front matter as `review: 2027-03-01`.
// Apart from the reading of a page, so that the screens take it without the parser of YAML.

/** The front matter of a page: what is between two lines of `---` at its start. */
export const FRONT_MATTER = /^﻿?---[ \t]*\r?\n([\s\S]*?)(?:^|\r?\n)---[ \t]*(?:\r?\n|$)/;

/** Whether a text is a day of the calendar, written as `2027-03-01`. */
export function isDay(text: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) return false;
  const day = new Date(`${text}T00:00:00Z`);
  return !Number.isNaN(day.getTime()) && day.toISOString().startsWith(text);
}

/**
 * The text of a page with the day of its next review written in its front matter, or taken
 * out of it when there is none. The rest of the page stays as it is.
 *
 * ```ts
 * withReview("# Fees\n", "2027-03-01"); // "---\nreview: 2027-03-01\n---\n# Fees\n"
 * ```
 */
export function withReview(content: string, day: string | null): string {
  const match = FRONT_MATTER.exec(content);
  if (!match) return day ? `---\nreview: ${day}\n---\n${content}` : content;
  const lines = (match[1] ?? "").split(/\r?\n/).filter((line) => line.trim() && !/^review[ \t]*:/.test(line));
  if (day) lines.push(`review: ${day}`);
  const body = content.slice(match[0].length);
  return lines.length ? `---\n${lines.join("\n")}\n---\n${body}` : body;
}
