// The panel that the button of a link opens under the toolbar: the words, and where they lead.
// One field takes a page of the wiki, found by typing its title, or an outside address. A path
// of the wiki has no `://`, so the two are never confused.
import type { EditorView } from "@codemirror/view";
import { fold } from "@lonely-wiki/core/links";
import { type FormEvent, type KeyboardEvent, useEffect, useId, useRef, useState } from "react";

import type { DocumentEntry } from "../api.ts";
import { kindName } from "../kind-names.ts";
import { t } from "../words.ts";
import { type LinkFound, removeLink, writeLink } from "./commands.ts";
import { linkTarget } from "./marks.ts";

const ADDRESS = /^(?:https?:\/\/|mailto:)\S+$/i;

/** The documents that a typed text may mean: a title that starts with it first, then one that holds it, then a path that does. */
export function documentsFor(typed: string, documents: readonly DocumentEntry[], most = 8): DocumentEntry[] {
  const wanted = fold(typed.trim());
  if (!wanted) return [];
  const rank = (one: DocumentEntry): number => {
    const title = fold(one.title);
    return title.startsWith(wanted) ? 0 : title.includes(wanted) ? 1 : fold(one.path).includes(wanted) ? 2 : 3;
  };
  return documents.map((one) => ({ one, rank: rank(one) })).filter((found) => found.rank < 3)
    .sort((a, b) => a.rank - b.rank || a.one.title.localeCompare(b.one.title)).slice(0, most).map((found) => found.one);
}

export function LinkPanel({ view, documents, found, onClose }: {
  view: EditorView; documents: readonly DocumentEntry[];
  /** The link at the caret, when the panel changes one, or the words that are selected. */
  found: LinkFound | { words: string };
  onClose: () => void;
}) {
  const existing = "from" in found ? found : null;
  const before = existing?.target ?? existing?.address ?? "";
  const [words, setWords] = useState(found.words);
  const [to, setTo] = useState(before);
  const [chosen, setChosen] = useState<DocumentEntry | null>(null);
  const [active, setActive] = useState(0);
  const [open, setOpen] = useState(false);
  const [problem, setProblem] = useState("");
  const list = useId();
  const [first, second] = [useRef<HTMLInputElement>(null), useRef<HTMLInputElement>(null)];
  // With words already there, what is missing is where they lead.
  useEffect(() => (found.words ? second : first).current?.focus(), []);
  const offered = open && !chosen && !ADDRESS.test(to.trim()) ? documentsFor(to, documents) : [];
  const at = Math.min(active, offered.length - 1);
  const pick = (document: DocumentEntry) => {
    setChosen(document);
    setTo(document.title);
    setOpen(false);
    setProblem("");
  };
  const close = () => {
    onClose();
    view.focus();
  };
  const save = (event: FormEvent) => {
    event.preventDefault();
    const typed = to.trim();
    const exact = documents.filter((one) => fold(one.title) === fold(typed) || fold(one.path) === fold(typed));
    const document = chosen ?? (exact.length === 1 ? exact[0] : undefined);
    // A link that is not changed keeps its target as it was written, with the heading it names.
    if (existing?.target && typed === existing.target) view.dispatch(writeLink(view.state, { words, target: existing.target }));
    else if (document) view.dispatch(writeLink(view.state, { words: words.trim() || document.title, target: linkTarget(document, documents) }));
    else if (ADDRESS.test(typed)) view.dispatch(writeLink(view.state, { words, address: typed }));
    else return setProblem(t("Choose a page from the list, or write an address that starts with https://."));
    close();
  };
  const keys = (event: KeyboardEvent<HTMLInputElement>) => {
    if (!offered.length) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      setActive((at + (event.key === "ArrowDown" ? 1 : offered.length - 1)) % offered.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      pick(offered[at] as DocumentEntry);
    }
  };
  return (
    <form className="link-panel" aria-label={t("Link")} onSubmit={save}
      onKeyDown={(event) => { if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); close(); } }}>
      <label>{t("Words")}<input ref={first} value={words} maxLength={400} onChange={(event) => setWords(event.target.value)} /></label>
      <label className="link-to">{t("Page or address")}
        <input ref={second} value={to} required spellCheck={false} autoCapitalize="none" autoComplete="off" placeholder={t("The title of a page, or https://…")}
          role="combobox" aria-autocomplete="list" aria-expanded={offered.length > 0} aria-controls={list} aria-activedescendant={offered.length ? `${list}-${at}` : undefined}
          onChange={(event) => { setTo(event.target.value); setChosen(null); setOpen(true); setActive(0); setProblem(""); }} onKeyDown={keys} onBlur={() => setOpen(false)} />
        <ul id={list} role="listbox" aria-label={t("Pages and documents of the wiki")} hidden={!offered.length}>
          {offered.map((one, index) => (
            // The pointer must not take the focus out of the field.
            <li key={one.path} id={`${list}-${index}`} role="option" aria-selected={index === at} onMouseDown={(event) => { event.preventDefault(); pick(one); }}>
              <span>{one.title}</span> <span className="quiet">{one.path}, {kindName(one.kind)}</span>
            </li>
          ))}
        </ul>
      </label>
      <button className="primary">{existing ? t("Change the link") : t("Add the link")}</button>
      {existing && <button type="button" onClick={() => { const spec = removeLink(view.state); if (spec) view.dispatch(spec); close(); }}>{t("Remove the link")}</button>}
      <button type="button" className="quiet-button" onClick={close}>{t("Cancel")}</button>
      {problem && <p className="problem" role="alert">{problem}</p>}
    </form>
  );
}
