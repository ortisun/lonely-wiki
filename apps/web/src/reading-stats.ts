const WORDS_PER_MINUTE = 200;

export function wordCount(text: string): number {
  let words = 0;
  for (const part of new Intl.Segmenter(undefined, { granularity: "word" }).segment(text)) {
    if (part.isWordLike) words++;
  }
  return words;
}

export const secondsToRead = (words: number) => Math.ceil(words * 60 / WORDS_PER_MINUTE);

/** The end of the text reaches the bottom of the viewport before the comments do.
 * A text already in full view has no scroll distance to measure. */
export function readingPercent(scroll: number, bottom: number, viewport: number): number | null {
  const distance = scroll + bottom - viewport;
  if (distance <= 1) return null;
  if (bottom <= viewport + 1) return 100;
  return Math.max(0, Math.floor(100 * scroll / distance));
}
