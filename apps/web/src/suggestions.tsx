// What the wiki suggests beside the text of a page while it is written: the words that could
// be links, the documents close to the paragraph, the places a reader would stumble on, and,
// where the installation asks for them, papers to cite. Each one is found by a rule that the
// person can check, never by a model, and nothing changes in the text without a press.
import type { EditorView } from "@codemirror/view";
import { Resolver, parseWikiLink } from "@lonely-wiki/core/links";
import { type Advice, MOST_PARAGRAPH, MOST_SENTENCE, type Mention, advice, mentions, paragraphAt } from "@lonely-wiki/core/suggest";
import { type FormEvent, type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import { type DocumentEntry, post, get, query } from "./api.ts";
import { type Source, cite } from "./cite.ts";
import { useSettled } from "./hooks.ts";
import { kindName } from "./kind-names.ts";
import { pageUrl } from "./router.tsx";
import type { PageHandle, Watched } from "./visual/handle.ts";
import { t } from "./words.ts";

interface Related { path: string; title: string; kind: DocumentEntry["kind"]; snippet: string }

/** What the text of a page shows by itself: the words that name a document, and what could be better. */
export function useFound(path: string, content: string, documents: readonly DocumentEntry[], on: boolean): { settled: string; links: Mention[]; places: Advice[] } {
  const settled = useSettled(content, 500);
  return useMemo(
    () => (on ? { settled, links: mentions(settled, documents, path), places: advice(settled, documents, path) } : { settled, links: [], places: [] }),
    [on, settled, documents, path],
  );
}

/** Write where the cursor is, inside the line. With a cursor that was never in the text, on a line of its own at the end. */
function write(handle: PageHandle, text: string): void {
  const { view } = handle;
  const { from, to } = view.state.selection.main;
  const top = /^---\n[\s\S]*?\n---[ \t]*(?:\n|$)/.exec(view.state.doc.toString())?.[0].length ?? 0;
  if (from === 0 || from < top) return handle.insert(text);
  view.dispatch({ changes: { from, to, insert: text }, selection: { anchor: from + text.length }, scrollIntoView: true });
  view.focus();
}

const show = (view: EditorView, from: number, to: number): void => {
  const end = view.state.doc.length;
  view.dispatch({ selection: { anchor: Math.min(from, end), head: Math.min(to, end) }, scrollIntoView: true });
  view.focus();
};

/** The passage of a search, with the words that were found marked. */
function Passage({ text }: { text: string }) {
  // The marks of Markdown say nothing in a passage of two lines.
  const parts = text.replace(/!?\[\[(?:[^\]|\u0001\u0002]*\|)?|\]\]|\*\*|`|^#+\s*/gm, "").split(/\u0001(.*?)\u0002/s);
  return <p className="quiet">{parts.map((part, index) => (index % 2 ? <mark key={index}>{part}</mark> : part))}</p>;
}

function Section({ name, count, empty, children }: { name: string; count: number; empty: string; children: ReactNode }) {
  return (
    <section>
      <h2>{name}{count > 0 && <span className="count">{count}</span>}</h2>
      {count > 0 ? children : <p className="quiet">{empty}</p>}
    </section>
  );
}

/** What an advice says, in the words of the person who reads it. */
function said(one: Advice): string {
  switch (one.kind) {
    case "same-title": return t("Another page has the title “{title}”. Two pages on one subject become two truths: write there, or give this one a title of its own.", { title: one.words });
    case "no-opening": return t("The page has sections and no opening. Say in a sentence or two what it is about, before “{heading}”.", { heading: one.words.replace(/^#+\s*/, "") });
    case "long-sentence": return t("A sentence of more than {most} words: “{start}”. Two shorter ones are easier to follow.", { most: MOST_SENTENCE, start: one.words });
    case "long-paragraph": return t("A paragraph of more than {most} words: “{start}”. A break or a list lets a reader scan it.", { most: MOST_PARAGRAPH, start: one.words });
    case "repeated-word": return t("The same word twice: “{words}”.", { words: one.words });
    case "left-for-later": return t("Left for later: “{words}”.", { words: one.words });
    case "heading-skips": return t("“{heading}” is more than one level below the heading before it.", { heading: one.words.replace(/^#+\s*/, "") });
    case "picture-without-words": return t("A picture with no description. Say between the brackets what it shows, for who cannot see it.");
    case "names-nothing": return t("No document is named “{target}” yet. The link waits for one.", { target: one.words });
  }
}

export function Suggestions({ path, content, links, places, documents, text, sources }: {
  path: string;
  /** The text once the person paused. */
  content: string;
  links: readonly Mention[];
  places: readonly Advice[];
  documents: readonly DocumentEntry[];
  text: Watched<PageHandle>;
  /** Whether this wiki asks an index of papers. */
  sources: boolean;
}) {
  const [related, setRelated] = useState<Related[]>([]);
  const asked = useRef("");

  // The documents close to the paragraph where the person writes, and to the whole page when the paragraph says too little.
  useEffect(() => {
    const cursor = text.current?.view.state.selection.main.head ?? content.length;
    const paragraph = paragraphAt(content, cursor);
    const key = `${path}\n${paragraph}`;
    if (asked.current === key) return undefined;
    asked.current = key;
    let current = true;
    const ask = (words: string) => post<Related[]>("/related", { path, text: words.slice(0, 6000) });
    void ask(paragraph)
      .then((found) => (found.length || paragraph === content ? found : ask(content)))
      .then((found) => { if (current) setRelated(found); }, () => { if (current) setRelated([]); });
    return () => { current = false; };
  }, [content, path, text]);

  // The documents that the text links to already, so that none is offered twice.
  const linked = useMemo(() => {
    const resolver = new Resolver(documents.map((one) => ({ id: one.id, path: one.path, title: one.title })));
    const ids = new Set<number>();
    for (const match of content.matchAll(/!?\[\[([^[\]\n]+)\]\]/g)) {
      const id = resolver.resolve(parseWikiLink(match[1] ?? "")?.target ?? "", path);
      if (id !== null) ids.add(id);
    }
    return new Set(documents.filter((one) => ids.has(one.id)).map((one) => one.path));
  }, [content, documents, path]);

  /** Turn words into links, as they are in the text now: it may have changed since the list was drawn. */
  const link = (wanted: readonly Mention[]) => {
    const view = text.current?.view;
    if (!view) return;
    const now = mentions(view.state.doc.toString(), documents, path).filter((one) => wanted.some((other) => other.path === one.path));
    if (now.length) view.dispatch({ changes: now.map(({ from, to, link: insert }) => ({ from, to, insert })), scrollIntoView: true });
    view.focus();
  };

  /** The shortest target that finds a document from this page: its title, when only it has that title. */
  const targetOf = (one: Related): string => {
    const resolver = new Resolver(documents.map((each) => ({ id: each.id, path: each.path, title: each.title })));
    const id = documents.find((each) => each.path === one.path)?.id;
    return id !== undefined && resolver.resolve(one.title, path) === id ? one.title : one.path;
  };

  return (
    <aside className="suggestions" aria-label={t("Suggestions")}>
      <Section name={t("Could be links")} count={links.length} empty={t("When the text names a page of the wiki, the words appear here, ready to become a link.")}>
        <ul>
          {links.map((one) => (
            <li key={one.path}>
              <p>“{one.words}” <span className="quiet">{t("names")}</span> <a href={pageUrl(one.path)} target="_blank" rel="noreferrer">{one.title}</a></p>
              <button type="button" onClick={() => link([one])} aria-label={t("Link “{words}” to {title}", { words: one.words, title: one.title })}>{t("Link|make it one")}</button>
            </li>
          ))}
        </ul>
        {links.length > 1 && <button type="button" className="quiet-button" onClick={() => link(links)}>{t("Link all {count}", { count: links.length })}</button>}
      </Section>

      <Section name={t("Close to what you write")} count={related.length} empty={t("The documents of the wiki that speak of the same things as your paragraph appear here.")}>
        <ul>
          {related.map((one) => (
            <li key={one.path}>
              <p><a href={pageUrl(one.path)} target="_blank" rel="noreferrer">{one.title}</a>{one.kind !== "page" && <span className="quiet"> · {kindName(one.kind)}</span>}</p>
              {one.snippet && <Passage text={one.snippet} />}
              {linked.has(one.path) ? <span className="quiet">{t("The text links to it")}</span> : (
                <span className="row">
                  <button type="button" onClick={() => { if (text.current) write(text.current, `[[${targetOf(one)}]]`); }} aria-label={t("Link to {title} where the cursor is", { title: one.title })}>{t("Link|make it one")}</button>
                  {one.kind !== "page" && <button type="button" className="quiet-button" onClick={() => text.current?.insert(`![[${one.path}]]`)} aria-label={t("Show {title} inside the page", { title: one.title })}>{t("Embed|put it in the page")}</button>}
                </span>
              )}
            </li>
          ))}
        </ul>
      </Section>

      <Section name={t("To look at again")} count={places.length} empty={t("Nothing a reader would stumble on: no long sentence, no repeated word, no link to nothing.")}>
        <ul>
          {places.map((one, index) => (
            <li key={`${one.kind}-${one.from}-${index}`}>
              <p>{said(one)}{one.other && <> <a href={pageUrl(one.other)} target="_blank" rel="noreferrer">{one.other}</a></>}</p>
              {one.to > one.from && <button type="button" className="quiet-button" onClick={() => { if (text.current) show(text.current.view, one.from, one.to); }}>{t("Show it in the text")}</button>}
            </li>
          ))}
        </ul>
      </Section>

      {sources && <Papers content={content} text={text} />}
    </aside>
  );
}

/** Papers to cite, asked of Crossref when the person presses the button, and never before. */
function Papers({ content, text }: { content: string; text: Watched<PageHandle> }) {
  const [words, setWords] = useState("");
  const [state, setState] = useState<{ asked: string; found: Source[]; problem: string; busy: boolean }>({ asked: "", found: [], problem: "", busy: false });
  const search = (event: FormEvent) => {
    event.preventDefault();
    const question = words.trim();
    if (!question) return;
    setState((before) => ({ ...before, busy: true, problem: "" }));
    get<Source[]>(query("/sources", { q: question })).then(
      (found) => setState({ asked: question, found, problem: "", busy: false }),
      (error: unknown) => setState({ asked: question, found: [], problem: error instanceof Error ? error.message : String(error), busy: false }),
    );
  };
  /** A mark where the cursor is, and the note at the foot of the page. */
  const add = (source: Source) => {
    const handle = text.current;
    if (!handle) return;
    const { view } = handle;
    const all = view.state.doc.toString();
    const { mark, note } = cite(source, all);
    const { from, to } = view.state.selection.main;
    const at = from === 0 ? all.replace(/\s+$/, "").length : from;
    const foot = note ? [{ from: all.length, insert: `${all.endsWith("\n") || all === "" ? "" : "\n"}\n${note}\n` }] : [];
    view.dispatch({ changes: [{ from: at, to: from === 0 ? at : to, insert: mark }, ...foot], selection: { anchor: at + mark.length }, scrollIntoView: true });
    view.focus();
  };
  const cited = (source: Source) => content.includes(`<${source.url}>`);
  return (
    <section>
      <h2>{t("Papers")}</h2>
      <form className="papers" onSubmit={search}>
        <input aria-label={t("Words to search papers for")} placeholder={t("Words to search papers for")} value={words} maxLength={300} onChange={(event) => setWords(event.target.value)} />
        <button disabled={state.busy || !words.trim()}>{state.busy ? t("Searching…") : t("Search")}</button>
      </form>
      <p className="quiet">{t("These words go to Crossref, a public index of published works. Nothing else of the wiki is sent.")}</p>
      {state.problem && <p className="problem" role="alert">{state.problem}</p>}
      {state.asked && !state.problem && !state.found.length && <p className="quiet" role="status">{t("Crossref has no work for “{words}”. Try fewer words, or the words of the field.", { words: state.asked })}</p>}
      <ul>
        {state.found.map((one) => (
          <li key={one.doi}>
            <p><a href={one.url} target="_blank" rel="noreferrer">{one.title}</a></p>
            <p className="quiet">{[one.authors.length > 3 ? t("{name} and others", { name: one.authors[0] ?? "" }) : one.authors.join(", "), one.year, one.where].filter(Boolean).join(" · ")}</p>
            {cited(one) ? <span className="quiet">{t("The page cites it")}</span>
              : <button type="button" onClick={() => add(one)} aria-label={t("Cite {title} where the cursor is", { title: one.title })}>{t("Cite")}</button>}
          </li>
        ))}
      </ul>
    </section>
  );
}
