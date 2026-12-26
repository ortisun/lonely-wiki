import { kindOf, nameOf } from "@lonely-wiki/core/kinds";
import { type ReactNode, useMemo, useState } from "react";

import type { DocumentEntry, Me } from "../api.ts";
import { Editor, type Saved, useOpened } from "../edit.tsx";
import { Icon } from "../icons.tsx";
import { rich, t } from "../words.ts";
import { BlockSave } from "./block-edit.tsx";
import { type BlockRequest, DiagramsInPlace, type InPlace, type InPlaceRequest } from "./in-place.ts";
import { Dialog } from "./shell.tsx";

/** Gives the screens inside it the editor that opens over the page, and says what a save did. */
export function InPlaceDiagrams({ me, documents, onChanged, children }: { me: Me; documents: readonly DocumentEntry[]; onChanged: () => void; children: ReactNode }) {
  const [request, setRequest] = useState<InPlaceRequest | null>(null);
  // A diagram written in the text of a page: saving it is a change of the page.
  const [block, setBlock] = useState<BlockRequest | null>(null);
  const [turn, setTurn] = useState(0);
  const [waits, setWaits] = useState<{ path: string; saved: Saved } | null>(null);
  const value = useMemo<InPlace | null>(() => (me.can.propose ? {
    turn,
    open: (next) => { setWaits(null); setBlock(null); setRequest(next); },
    openBlock: (next) => { setWaits(null); setRequest(null); setBlock(next); },
  } : null), [me.can.propose, turn]);
  const saved = (result: Saved, document?: string) => {
    const path = request?.path ?? block?.page;
    if (path === undefined) return;
    // A diagram that became a document is now an embed of the page: the focus goes to its Edit.
    if (block) focusAgain(document === undefined ? `[data-edit-block="${block.index}"]` : `[data-edit-embed="${CSS.escape(document)}"]`);
    setRequest(null);
    setBlock(null);
    setTurn((before) => before + 1);
    onChanged();
    request?.onSaved?.();
    if (result.status === "proposed" || result.merged.length) setWaits({ path, saved: result });
  };
  return (
    <DiagramsInPlace value={value}>
      {children}
      {request && <Overlay key={request.path} path={request.path} me={me} documents={documents} onClose={() => setRequest(null)} onSaved={saved} />}
      {block && <BlockSave key={`${block.page}:${block.revision}:${block.index}`} request={block} documents={documents} onClose={() => setBlock(null)} onSaved={saved} />}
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

/**
 * After a save the page is drawn again, and with it the button that opened the dialog, so the
 * focus that the dialog gives back lands on a button that is gone. For three seconds the focus
 * goes to the Edit of the same diagram, which `mine` finds, whenever it is lost, or taken by a
 * frame that finished loading, and is left alone as soon as the person moves it.
 */
function focusAgain(mine: string): void {
  const until = Date.now() + 3000;
  const look = () => {
    const now = document.activeElement;
    if (!now || now === document.body || !now.isConnected || now.tagName === "IFRAME") document.querySelector<HTMLElement>(mine)?.focus();
    else if (!now.matches(mine)) return;
    if (Date.now() < until) setTimeout(look, 150);
  };
  setTimeout(look);
}

function Overlay({ path, me, documents, onClose, onSaved }: { path: string; me: Me; documents: readonly DocumentEntry[]; onClose: () => void; onSaved: (saved: Saved) => void }) {
  const { opened, problem, open } = useOpened(path, me.can.publish);
  const kind = kindOf(path);
  const waiting = (content: ReactNode) => (
    <div className="dialog-wait" onKeyDown={(event) => { if (event.key === "Escape") onClose(); }}>
      {content}
      <div className="actions"><button onClick={onClose}>{t("Close")}</button></div>
    </div>
  );
  return (
    <Dialog label={t("Edit {name}", { name: nameOf(path) })}>
      {!kind ? waiting(<p className="problem" role="alert">{rich("The wiki does not know the kind of {path}.", { path: <code>{path}</code> })}</p>)
        : problem ? waiting(<><p className="problem" role="alert">{t("The diagram could not be opened: {problem}", { problem })}</p><button onClick={open}>{t("Try again")}</button></>)
        : !opened ? waiting(<p className="quiet" role="status">{t("Opening {path}…", { path })}</p>)
        : <Editor key={`${path}:${opened.revision}`} within path={path} kind={kind} opened={opened} documents={documents} onSaved={onSaved} onClose={onClose} />}
    </Dialog>
  );
}
