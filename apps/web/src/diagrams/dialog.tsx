import { kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import type { DocumentEntry, Me } from "../api.ts";
import { Editor, type Saved, useOpened } from "../edit.tsx";
import { Icon } from "../icons.tsx";
import { rich, t } from "../words.ts";
import { DiagramsInPlace, type InPlace, type InPlaceRequest } from "./in-place.ts";

/** Gives the screens inside it the editor that opens over the page, and says what a save did. */
export function InPlaceDiagrams({ me, documents, onChanged, children }: { me: Me; documents: readonly DocumentEntry[]; onChanged: () => void; children: ReactNode }) {
  const [request, setRequest] = useState<InPlaceRequest | null>(null);
  const [turn, setTurn] = useState(0);
  const [waits, setWaits] = useState<{ path: string; saved: Saved } | null>(null);
  const value = useMemo<InPlace | null>(() => (me.can.propose ? { turn, open: (next) => { setWaits(null); setRequest(next); } } : null), [me.can.propose, turn]);
  const saved = (result: Saved) => {
    if (!request) return;
    setRequest(null);
    setTurn((before) => before + 1);
    onChanged();
    request.onSaved?.();
    if (result.status === "proposed" || result.merged.length) setWaits({ path: request.path, saved: result });
  };
  return (
    <DiagramsInPlace value={value}>
      {children}
      {request && <Overlay key={request.path} path={request.path} me={me} documents={documents} onClose={() => setRequest(null)} onSaved={saved} />}
      {waits && (
        <p className="toast" role="status">
          <span>{waits.saved.status === "proposed"
            ? rich("The change to {name} waits for a review, so the page still shows the version of before.", { name: <strong>{nameOf(waits.path)}</strong> })
            : rich("{name} was saved, joined with what someone changed meanwhile.", { name: <strong>{nameOf(waits.path)}</strong> })}</span>
          <a href={`/changes/${waits.saved.id}`} onClick={() => setWaits(null)}>{t("See the change")}</a>
          <button className="icon-button" aria-label={t("Close this note")} onClick={() => setWaits(null)}><Icon name="close" /></button>
        </p>
      )}
    </DiagramsInPlace>
  );
}

function Overlay({ path, me, documents, onClose, onSaved }: { path: string; me: Me; documents: readonly DocumentEntry[]; onClose: () => void; onSaved: (saved: Saved) => void }) {
  const { opened, problem, open } = useOpened(path, me.can.publish);
  const box = useRef<HTMLDivElement>(null);
  const kind = kindOf(path);
  // The page under the editor answers nothing while the editor is open, and gets the focus back after.
  useEffect(() => {
    const page = document.getElementById("app");
    const before = document.activeElement as HTMLElement | null;
    page?.setAttribute("inert", "");
    document.body.style.overflow = "hidden";
    if (!box.current?.contains(document.activeElement)) box.current?.focus();
    return () => {
      page?.removeAttribute("inert");
      document.body.style.overflow = "";
      before?.focus?.();
    };
  }, []);
  const waiting = (content: ReactNode) => (
    <div className="dialog-wait" onKeyDown={(event) => { if (event.key === "Escape") onClose(); }}>
      {content}
      <div className="actions"><button onClick={onClose}>{t("Close")}</button></div>
    </div>
  );
  return createPortal(
    <div className="overlay">
      <div className="dialog" role="dialog" aria-modal="true" aria-label={t("Edit {name}", { name: nameOf(path) })} ref={box} tabIndex={-1}>
        {!kind ? waiting(<p className="problem" role="alert">{rich("The wiki does not know the kind of {path}.", { path: <code>{path}</code> })}</p>)
          : problem ? waiting(<><p className="problem" role="alert">{t("The diagram could not be opened: {problem}", { problem })}</p><button onClick={open}>{t("Try again")}</button></>)
          : !opened ? waiting(<p className="quiet" role="status">{t("Opening {path}…", { path })}</p>)
          : <Editor key={`${path}:${opened.revision}`} within path={path} kind={kind} opened={opened} documents={documents} onSaved={onSaved} onClose={onClose} />}
      </div>
    </div>,
    document.body,
  );
}
