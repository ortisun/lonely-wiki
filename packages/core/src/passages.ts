// A passage of a text, kept by its own words and by the words around it, so that it is found
// again after the text around it changes. It is the text quote selector of the Web Annotation
// model of the W3C: no position is kept, since a position is wrong after the first edit.

export interface Passage {
  /** The words of the passage. */
  quote: string;
  /** The words just before it and just after it, which tell it from the same words elsewhere. */
  prefix: string;
  suffix: string;
}

/** A stretch of a text, from `start` up to `end`, which is not included. */
export interface Stretch {
  start: number;
  end: number;
}

/** The longest passage that is kept, in characters. */
export const MOST_QUOTE = 2000;
const AROUND = 32;

/** A text as passages see it: every run of white space is one space. */
export const squeeze = (text: string): string => text.replace(/\s+/g, " ");

/**
 * The passage between two places of a squeezed text, without the spaces at its ends, and where
 * it is. Nothing when only spaces are between them.
 *
 * ```ts
 * passageAt("One retry, by the acquirer.", 4, 9); // { quote: "retry", prefix: "One ", suffix: ", by the acquirer.", start: 4, end: 9 }
 * ```
 */
export function passageAt(text: string, start: number, end: number): (Passage & Stretch) | null {
  while (start < end && text[start] === " ") start++;
  while (end > start && text[end - 1] === " ") end--;
  if (end <= start) return null;
  return { quote: text.slice(start, end), prefix: text.slice(Math.max(0, start - AROUND), start), suffix: text.slice(end, end + AROUND), start, end };
}

/**
 * Where a passage is in a squeezed text, or nothing when its words are not there any more.
 * When the words are there more than once, the place whose surroundings fit best wins.
 */
export function locate(text: string, { quote, prefix, suffix }: Passage): Stretch | null {
  if (!quote) return null;
  let best: number | null = null;
  let fit = -1;
  for (let at = text.indexOf(quote); at !== -1; at = text.indexOf(quote, at + 1)) {
    const before = text.slice(Math.max(0, at - prefix.length), at);
    const after = text.slice(at + quote.length, at + quote.length + suffix.length);
    let score = 0;
    while (score < before.length && score < prefix.length && before.at(-1 - score) === prefix.at(-1 - score)) score++;
    let ahead = 0;
    while (ahead < after.length && after[ahead] === suffix[ahead]) ahead++;
    if (score + ahead > fit) [best, fit] = [at, score + ahead];
  }
  return best === null ? null : { start: best, end: best + quote.length };
}

/** A stretch that someone marked. */
export interface Marked extends Stretch {
  person: number;
}

/**
 * The stretches that at least `least` different people marked, each with the most people that
 * marked a part of it. A stretch shorter than three characters is two marks that only touch.
 *
 * ```ts
 * popular([{ person: 1, start: 0, end: 10 }, { person: 2, start: 4, end: 14 }], 2); // [{ start: 4, end: 10, people: 2 }]
 * ```
 */
export function popular(marks: readonly Marked[], least: number): (Stretch & { people: number })[] {
  const cuts = [...new Set(marks.flatMap(({ start, end }) => [start, end]))].sort((a, b) => a - b);
  const found: (Stretch & { people: number })[] = [];
  for (const [index, start] of cuts.entries()) {
    const end = cuts[index + 1];
    if (end === undefined) break;
    const people = new Set(marks.filter((one) => one.start <= start && one.end >= end).map(({ person }) => person)).size;
    if (people < least) continue;
    const last = found.at(-1);
    if (last?.end === start) [last.end, last.people] = [end, Math.max(last.people, people)];
    else found.push({ start, end, people });
  }
  return found.filter(({ start, end }) => end - start >= 3);
}
