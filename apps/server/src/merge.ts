// Join two edits of one text that started from the same version, as git does: when they touch
// different lines, both stay. When they touch the same lines, or lines side by side, only a
// person or the agent that wrote can say which one is right.
import { diffArrays } from "diff";

interface Region {
  /** The lines of the base that the edit replaces, from `start` up to and without `end`. */
  start: number;
  end: number;
  lines: string[];
}

/** The joined text, or null when the two edits meet. */
export function merge(base: string, ours: string, theirs: string): string | null {
  if (ours === theirs || theirs === base) return ours;
  if (ours === base) return theirs;
  const lines = cut(base);
  const [left, right] = [regions(lines, cut(ours)), regions(lines, cut(theirs))];
  const all: Region[] = [...left];
  for (const region of right) {
    const met = left.filter((one) => one.start <= region.end && region.start <= one.end);
    if (!met.length) all.push(region);
    else if (met.length > 1 || !same(met[0] as Region, region)) return null;
  }
  const result: string[] = [];
  let at = 0;
  for (const { start, end, lines: written } of all.sort((a, b) => a.start - b.start)) {
    result.push(...lines.slice(at, start), ...written);
    at = end;
  }
  return [...result, ...lines.slice(at)].join("");
}

/** Lines with their ends, so that a missing last end of line is a change like any other. */
function cut(text: string): string[] {
  return text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
}

function regions(base: string[], edited: string[]): Region[] {
  const found: Region[] = [];
  let at = 0;
  let open: Region | null = null;
  for (const { added, removed, value } of diffArrays(base, edited)) {
    if (!added && !removed) { at += value.length; open = null; continue; }
    if (!open) { open = { start: at, end: at, lines: [] }; found.push(open); }
    if (added) open.lines.push(...value);
    else { at += value.length; open.end = at; }
  }
  return found;
}

function same(a: Region, b: Region): boolean {
  return a.start === b.start && a.end === b.end && a.lines.length === b.lines.length && a.lines.every((line, index) => line === b.lines[index]);
}
