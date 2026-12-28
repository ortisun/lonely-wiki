import "./move.css";
import { folderOf, kindOf } from "@wiki-pp/core/kinds";
import { createContext, type DragEvent, type ReactNode, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { ApiError, type DocumentEntry, post, submit } from "./api.ts";
import { Compare } from "./compare.tsx";
import { Picker } from "./controls.tsx";
import { useAction } from "./hooks.ts";
import { Icon, KindMark } from "./icons.tsx";
import { type Move, type Plan, blocked, destination, foldersOf, inFolder, normalized, writes } from "./move-plan.ts";
import { go, pageUrl } from "./router.tsx";
import { hasUnsaved, listenUnsaved } from "./unsaved.ts";
import { plural, t } from "./words.ts";

type Source = Pick<DocumentEntry, "path" | "current_revision_id">;
interface Actions {
  start: (source: Source, folder?: string) => void;
  drag: (event: DragEvent, doc: DocumentEntry) => void;
  active: boolean;
  dragged: () => DocumentEntry | null;
  end: () => void;
  folders: string[];
}
const Moving = createContext<Actions | null>(null);
export const useMoves = () => useContext(Moving);
const dragType = "application/x-lonely-wiki-document";

export function Moves({ enabled, children, documents, onChanged }: {
  enabled: boolean; children: ReactNode; documents: readonly DocumentEntry[]; onChanged: () => void;
}) {
  const [move, setMove] = useState<Move | null>(null);
  const [active, setActive] = useState(false);
  const dragged = useRef<DocumentEntry | null>(null);
  const actions = useMemo<Actions | null>(() => !enabled ? null : ({
    folders: foldersOf(documents),
    start: ({ path, current_revision_id }, folder) => setMove({
      path, new_path: folder === undefined ? path : inFolder(path, folder), base_revision: current_revision_id,
    }),
    drag(event, doc) {
      dragged.current = doc;
      setActive(true);
      event.dataTransfer.clearData();
      event.dataTransfer.setData(dragType, String(doc.id));
      event.dataTransfer.effectAllowed = "move";
    },
    active,
    dragged: () => dragged.current,
    end: () => { dragged.current = null; setActive(false); },
  }), [documents, enabled, active]);
  return <Moving value={actions}>
    {children}
    {move && actions && <MoveDialog initial={[move]} onClose={() => setMove(null)} onSent={(result, path) => {
      setMove(null);
      document.querySelector<HTMLDialogElement>(".nav-drawer[open]")?.close();
      onChanged();
      go(result.status === "proposed" ? "/changes/" + result.id : pageUrl(path));
    }} />}
  </Moving>;
}

export function DocumentRow({ doc, current }: { doc: DocumentEntry; current: string }) {
  const actions = useMoves();
  const title = t("Move {title}", { title: doc.title });
  return <div className="doc-row">
    <a href={pageUrl(doc.path)} title={doc.path} aria-current={doc.path === current ? "page" : undefined}
      draggable={!!actions} onDragStart={(event) => actions?.drag(event, doc)} onDragEnd={actions?.end}>
      <KindMark kind={doc.kind} /><span>{doc.title}</span>
    </a>
    {actions && <button type="button" className="icon-button" aria-label={title} title={title}
      onClick={() => actions.start(doc)}><Icon name="move" /></button>}
  </div>;
}

/** A local drag only carries the document id. Neither paths from another tab nor file drops
 * can trigger a move. Dropping opens the same review as the keyboard button. */
export function useDropFolder(folder: string) {
  const actions = useMoves();
  const [over, setOver] = useState(false);
  useEffect(() => { if (!actions?.active) setOver(false); }, [actions?.active]);
  return {
    "data-drop": over,
    "data-dragging": !!actions?.active,
    onDragOver(event: DragEvent<HTMLElement>) {
      if (!actions?.dragged() || !event.dataTransfer.types.includes(dragType)) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = "move";
      setOver(true);
    },
    onDragLeave(event: DragEvent<HTMLElement>) {
      if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setOver(false);
    },
    onDrop(event: DragEvent<HTMLElement>) {
      setOver(false);
      const doc = actions?.dragged();
      if (!doc || !actions || event.dataTransfer.getData(dragType) !== String(doc.id)) return;
      event.preventDefault();
      actions.end();
      actions.start(doc, folder);
    },
  };
}

export async function previewMoves(moves: Move[]): Promise<Plan> {
  try {
    return await post<Plan>("/move-preview", { moves: moves.map(normalized) });
  } catch (error) {
    if (error instanceof ApiError) {
      const details = error.details as {code?: string; path?: string} | null;
      const path = details?.path;
      if (path && details?.code === "occupied") throw new Error(t("A document already exists at {path}. Choose another path.", { path }));
      if (path && details?.code === "stale") throw new Error(t("Reload {path} before moving it.", { path }));
      if (path && details?.code === "references") throw new Error(t("The move cannot preserve all references in {path}.", { path }));
      if (error.status === 403 || details?.code === "closed") throw new Error(t("This move affects restricted content. Ask someone with access to review it."));
    }
    throw error;
  }
}

interface Props {
  initial: Move[];
  proposeOnly?: boolean;
  onClose: () => void;
  onSent: (result: { id: number; status: string }, path: string) => void;
}

export function MoveDialog({ initial, onClose, onSent, proposeOnly = false }: Props) {
  const actions = useMoves();
  const dialog = useRef<HTMLDialogElement>(null);
  const [portal, setPortal] = useState<HTMLDialogElement | null>(null);
  const content = useRef<HTMLDivElement>(null);
  const [moves, setMoves] = useState(initial);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [changed, setChanged] = useState(false);
  const [saving, save] = useState(false);
  const { busy, error, run, clear } = useAction();
  const unsaved = useSyncExternalStore(listenUnsaved, hasUnsaved, hasUnsaved);
  const check = () => previewMoves(moves);
  const preview = () => run(async () => {
    setChanged(false);
    const next = await check();
    setMoves(moves.map(normalized));
    setPlan(next);
    content.current?.focus();
  });
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    setPortal(el);
    if (initial.every((move) => !destination(move)) && !unsaved) void preview();
    else el.querySelector<HTMLInputElement>(".move-fields label > input")?.focus();
    return () => el.close();
  }, []);
  const cannotConfirm = !plan || blocked(plan) || unsaved;
  const publish = !!plan?.may_publish && !proposeOnly;
  const confirm = () => {
    if (cannotConfirm || !plan) return;
    void run(async () => {
      save(true);
      try {
        // The source and all rewritten documents must still be exactly what was reviewed.
        const latest = await check();
        if (JSON.stringify(plan) !== JSON.stringify(latest)) {
          setChanged(true);
          setPlan(latest);
          content.current?.scrollTo(0, 0);
          return;
        }
        const first = moves[0]!;
        const message = proposeOnly ? t("AI draft · {path}", { path: first.path }) :
          t("Move {from} to {to}", { from: first.path, to: first.new_path });
        const result = await submit(message, writes(plan), publish, plan.move_revision).catch((reason: unknown) => {
          if (reason instanceof ApiError && reason.status === 409) {
            setPlan(null);
            throw new Error(t("The wiki changed. Preview the move again before confirming."));
          }
          throw reason;
        });
        onSent(result, first.new_path);
      } finally { save(false); }
    });
  };
  const edit = (next: Move[]) => { clear(); setChanged(false); setPlan(null); setMoves(next); };
  const invalid = moves.some((move) => destination(move));
  const references = plan?.edits.filter((one) => one.content != null) ?? [];
  return <dialog className="move-dialog" ref={dialog} aria-labelledby="move-heading"
    onCancel={(event) => { event.preventDefault(); if (!saving) onClose(); }}>
    <header>
      <Icon name="move" size={20} /><h2 id="move-heading">{plan ? t("Review the move") : t("Move")}</h2>
      <button type="button" className="icon-button" aria-label={t("Close")} onClick={onClose} disabled={saving}><Icon name="close" /></button>
    </header>
    <div className="move-content" tabIndex={-1} ref={content}>
      {unsaved ? <p className="notice">{t("Finish your current edits before moving documents.")}</p> :
        plan ? <>
          {changed && <p className="notice" role="alert">{t("The wiki changed. Review the new preview and confirm again.")}</p>}
          {moves.map((one) => <div className="move-route" key={one.path}>
            <code>{one.path}</code><Icon name="move" /><code>{one.new_path}</code>
          </div>)}
          {plan.reports.map((report) => <div key={report.path}>
            {report.problems.map((problem) => <p className="problem" key={problem}>{report.path} · {problem}</p>)}
            {(report.conflict || report.merged) && <p className="problem">{t("Reload {path} before moving it.", { path: report.path })}</p>}
            {report.warnings.map((warning) => <p className="warning" key={warning}>{report.path} · {warning}</p>)}
          </div>)}
          <h3>{t("Internal references")}</h3>
          <p className="quiet">{references.length ? plural(references.length, "Update links in {count} document.", "Update links in {count} documents.") :
            t("No internal links need to be rewritten.")}</p>
          {references.map((one) => <Reference key={one.path} path={one.path} before={one.before!} after={one.content!} />)}
          {!publish && <p className="notice">{t("The wiki will publish only after approval.")}</p>}
        </> : busy ? <p role="status">{t("Checking references…")}</p> :
        <form id="move-path" noValidate onSubmit={(e) => { e.preventDefault(); if (!invalid) void preview(); }}>
          {moves.map((one, index) => {
            const folder = folderOf(one.new_path);
            const folders = actions?.folders ?? [];
            const update = (new_path: string) => edit(moves.map((item, at) => at === index ? { ...item, new_path } : item));
            const issue = destination(one);
            return <div className="move-fields" key={one.path}>
              <code>{one.path}</code>
              <Picker label={t("Destination folder")} value={folder} portal={portal}
                onChange={(value) => update(inFolder(one.new_path || one.path, value))}
                options={[{ value: "", label: t("Top folder"), icon: "library" },
                  ...(!folder || folders.includes(folder) ? folders : [folder, ...folders]).map((value) => ({ value, label: value, icon: "folder" as const }))]} />
              <label>{t("New path")}<input value={one.new_path} required spellCheck={false} autoCapitalize="none"
                aria-invalid={issue && issue !== "same" ? true : undefined} aria-describedby={"move-note-" + index} onChange={(e) => update(e.target.value)} /></label>
              <span id={"move-note-" + index} className={issue && issue !== "same" ? "field-issue" : "quiet"}>
                {issue === "format" ? t("Keep the file extension.") : issue === "invalid" ? t("Enter a valid path including the file extension.") :
                  t("Choose a different folder or enter a new path, including the filename.")}</span>
              {moves.length > 1 && <button type="button" onClick={() => edit(moves.filter((_, at) => at !== index))}>{t("Remove from draft")}</button>}
            </div>;
          })}
        </form>}
      {error && <p className="problem" role="alert">{error}</p>}
    </div>
    <footer>
      {plan && <button type="button" disabled={busy} onClick={() => edit(moves)}><Icon name="edit" />{t("Edit")}</button>}
      <button type="button" disabled={saving} onClick={onClose}>{t("Cancel")}</button>
      {!unsaved && (plan
        ? <button type="button" className="primary" disabled={busy || cannotConfirm} onClick={confirm}>
            {publish ? t("Confirm move") : t("Confirm and propose")}</button>
        : <button className="primary" disabled={busy || invalid} form="move-path">{t("Preview")}</button>)}
    </footer>
  </dialog>;
}

function Reference({ path, before, after }: {path: string; before: string; after: string}) {
  const [open, toggle] = useState(false);
  return <details onToggle={(e) => toggle(e.currentTarget.open)}>
    <summary>{path}</summary>
    {open && <Compare path={path} kind={kindOf(path) ?? "page"} title={path} before={before} after={after} />}
  </details>;
}
