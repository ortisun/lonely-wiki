// The words that carry the subject of a text: what the wiki searches for, to show the
// documents close to what a person writes. No model reads the text. The words that are in
// every text are left out, and the ones written most come first.
import { fold } from "@lonely-wiki/core";

/** How many words are asked for: more would find every document of a small wiki. */
export const MOST_KEYWORDS = 12;

// The words of English and of Portuguese that say nothing of a subject. A short list on
// purpose: the search engine drops the rest by itself, and a word wrongly here is a subject
// that nobody finds.
const COMMON = new Set(`
a about after all also an and any are as at be because been before but by can could did do does each for from had has have he her
here his how if in into is it its may more most must no not of on one only or other our out see she should so some such than that
the their them then there these they this those to under up was we were what when where which who why will with would you your
à ao aos as às com como da das de dela dele do dos e é ela ele em entre era essa esse esta está estão este eu foi há isso isto já
la lhe mais mas me mesmo na nas não nem no nos nós o os ou para pela pelas pelo pelos por porque quando que quem se sem ser seu
seus são só sua suas também tem têm ter um uma umas uns você
`.split(/\s+/).filter(Boolean).map(fold));

/**
 * The words of a text that carry its subject, the most written first and then in the order
 * of the text, at most {@link MOST_KEYWORDS}. Code, addresses and the marks of Markdown are
 * not words. Each word is letters and digits only, so it is safe inside a search.
 */
export function keywords(text: string): string[] {
  const prose = text
    .replace(/^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]*[ \t]*$|$(?![\s\S]))/gm, " ")
    .replace(/(`+)(?!`)[\s\S]*?[^`]\1(?!`)/g, " ")
    .replace(/\b(?:https?:\/\/|www\.)\S+/g, " ")
    .replace(/\]\([^)\n]*\)/g, " ")
    .replace(/<[^>\n]+>/g, " ");
  const counts = new Map<string, { word: string; count: number; first: number }>();
  let at = 0;
  for (const [word] of prose.matchAll(/\p{L}[\p{L}\p{N}]*/gu)) {
    const key = fold(word);
    at += 1;
    if (key.length < 3 || COMMON.has(key)) continue;
    const known = counts.get(key);
    if (known) known.count += 1;
    else counts.set(key, { word: word.toLowerCase(), count: 1, first: at });
  }
  return [...counts.values()].sort((a, b) => b.count - a.count || a.first - b.first).slice(0, MOST_KEYWORDS).map(({ word }) => word);
}
