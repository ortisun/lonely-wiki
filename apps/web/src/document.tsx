import { type ReactNode, useContext, useEffect, useState } from "react";

import { type Backlink, type Me, type OutgoingLink, type WikiDocument, query, submit } from "./api.ts";
import { PageBody } from "./body.tsx";
import { Comments } from "./comments.tsx";
import { DiagramsInPlace, editsInPlace } from "./diagrams/in-place.ts";
import { DiagramView } from "./diagrams/view.tsx";
import { day, useAction, useApi, useTitle, when } from "./hooks.ts";
import { Icon, KindMark } from "./icons.tsx";
import { kindName, relationName } from "./kind-names.ts";
import { editUrl, go, historyUrl, pageUrl } from "./router.tsx";

export function DocumentScreen({ path, me, onChanged }: { path: string; me: Me; onChanged: () => void }) {
  const { data, error, reload } = useApi<WikiDocument>(query("/document", { path }));
  const inPlace = useContext(DiagramsInPlace);
  const turn = inPlace?.turn ?? 0;
  // A diagram of this page, or this diagram, was saved in the editor that opens over the page.
  useEffect(() => { if (turn) reload(); }, [turn, reload]);
  const [panel, setPanel] = useState<"move" | "delete" | null>(null);
  const shown = data?.path === path || data?.path === `${path}.md` || (data && !error) ? data : null;
  useTitle(shown?.title ?? path);
  if (error) {
    const missing = "status" in error && error.status === 404;
    return (
      <main className="screen">
        <h1>{!missing ? "The page could not be loaded" : me.visitor ? "Nothing is published here" : "This page is not written yet"}</h1>
        <p>{missing ? <>Nothing is at <code>{path}</code>.</> : error.message}</p>
        {missing && me.visitor && <p>If you have access to this wiki, <a href="/sign-in">sign in</a>: some pages are not public.</p>}
        {missing && me.can.propose && <a className="button primary" href={newUrl(path)}>Write it</a>}
      </main>
    );
  }
  if (!shown) return <main className="screen"><p className="quiet">Loading {path}…</p></main>;
  const writable = me.can.propose && !shown.deleted;
  return (
    <main className={`screen document ${shown.kind === "page" ? "" : "wide"}`}>
      <article>
        <header className="document-head">
          <Crumbs path={shown.path} />
          <h1>{shown.title}</h1>
          <p className="byline">
            <span className="kind"><KindMark kind={shown.kind} />{kindName(shown.kind)}</span>
            <span>Created by <strong>{shown.created_by}</strong>{shown.created_by_kind === "agent" && " (agent)"}, {day(shown.created_at)}</span>
            {shown.revisions !== 1 && <span>Last edited by <strong>{shown.author}</strong>, {day(shown.updated_at)}</span>}
          </p>
          <div className="toolbar">
            {writable && (inPlace && editsInPlace(shown.kind)
              ? <button onClick={() => inPlace.open({ path: shown.path })}><Icon name="edit" />Edit</button>
              : <a className="button" href={editUrl(shown.path)}><Icon name="edit" />Edit</a>)}
            {!me.visitor && <a className="button quiet-button" href={historyUrl(shown.path)}><Icon name="history" />History</a>}
            <a className="button quiet-button" href={`/graph?around=${encodeURIComponent(shown.path)}`}><Icon name="graph" />Graph</a>
            {writable && <>
              <button className="quiet-button" aria-expanded={panel === "move"} onClick={() => setPanel(panel === "move" ? null : "move")}><Icon name="move" />Move</button>
              <button className="quiet-button" aria-expanded={panel === "delete"} onClick={() => setPanel(panel === "delete" ? null : "delete")}><Icon name="trash" />Delete</button>
            </>}
          </div>
          {panel && <ChangePath key={panel} action={panel} document={shown} onClose={() => setPanel(null)} onChanged={onChanged} />}
          {shown.deleted && <p className="notice">This document was deleted. Its <a href={historyUrl(shown.path)}>history</a> can restore it.</p>}
        </header>
        {shown.kind === "page" ? <PageBody html={withoutTitle(shown)} /> : <div className="sheet"><DiagramView {...shown} /></div>}
        {!me.visitor && <Comments path={shown.path} mayComment={me.can.comment && !shown.deleted} />}
      </article>
      <aside className="margin" aria-label="About this document">
        <Connections links={shown.links} backlinks={shown.backlinks} />
        {shown.headings && shown.headings.length > 2 && (
          <Section title="On this page">
            <ul>{shown.headings.map(({ id, text, level }) => <li key={id} data-level={level}><a href={`#${id}`}>{text}</a></li>)}</ul>
          </Section>
        )}
        <Section title="History">
          <dl className="facts">
            <dt>Created</dt><dd>{shown.created_by}{shown.created_by_kind === "agent" && " (agent)"}<br /><span className="quiet">{when(shown.created_at)}</span></dd>
            <dt>Last edited</dt><dd>{shown.author}<br /><span className="quiet">{when(shown.updated_at)}</span></dd>
            <dt>Last change</dt><dd>{shown.message}</dd>
          </dl>
          {shown.revisions !== null && <p><a href={historyUrl(shown.path)}>{shown.revisions === 1 ? "1 revision" : `All ${shown.revisions} revisions`}</a></p>}
        </Section>
        {shown.tags.length > 0 && (
          <Section title="Tags">
            <p className="tags">{shown.tags.map((tag) => <a key={tag} href={`/search?q=${encodeURIComponent(`tag:${tag}`)}`}>{tag}</a>)}</p>
          </Section>
        )}
      </aside>
    </main>
  );
}

/** A page that opens with its own title shows it once, above the actions. */
function withoutTitle({ html = "", headings, title }: WikiDocument): string {
  const first = headings?.[0];
  return first?.level === 1 && first.text === title ? html.replace(/^\s*<h1[^>]*>[\s\S]*?<\/h1>/, "") : html;
}

/** Where a document is: its folders, then its file. */
export function Crumbs({ path }: { path: string }) {
  const parts = path.split("/");
  return (
    <p className="where" aria-label={`At ${path}`}>
      {parts.map((part, index) => <span key={index} className={index === parts.length - 1 ? "file" : "folder"}>{part}</span>)}
    </p>
  );
}

export const newUrl = (path = ""): string => `/new${path ? `?path=${encodeURIComponent(path)}` : ""}`;

function Section({ title, children }: { title: string; children: ReactNode }) {
  return <section><h2>{title}</h2>{children}</section>;
}

/** The relations of a document, the typed ones first, since someone gave them a name. */
export function Connections({ links, backlinks }: { links: readonly OutgoingLink[]; backlinks: readonly Backlink[] }) {
  const groups = new Map<string, OutgoingLink[]>();
  for (const link of links) groups.set(link.relation, [...(groups.get(link.relation) ?? []), link]);
  const plain = (relation: string) => Number(["links", "embeds", "draws"].includes(relation));
  const order = [...groups.keys()].sort((a, b) => plain(a) - plain(b));
  return (
    <>
      {order.map((relation) => (
        <Section key={relation} title={relation === "links" ? "Links to" : relationName(relation)}>
          <ul>{groups.get(relation)?.map(({ target, path, title }) => (
            <li key={target}>{path ? <a href={pageUrl(path)}>{title}</a> : <a className="missing" href={newUrl(target)}>{target}</a>}</li>
          ))}</ul>
        </Section>
      ))}
      <Section title="Linked from">
        {backlinks.length ? (
          <ul>{backlinks.map(({ path, title, relations }) => {
            const named = relations.filter((one) => one !== "links");
            return <li key={path}><a href={pageUrl(path)}>{title}</a>{named.length > 0 && <span className="quiet"> {named.map(relationName).join(", ").toLowerCase()}</span>}</li>;
          })}</ul>
        ) : <p className="quiet">Nothing links here yet.</p>}
      </Section>
    </>
  );
}

function ChangePath({ action, document, onClose, onChanged }: { action: "move" | "delete"; document: WikiDocument; onClose: () => void; onChanged: () => void }) {
  const [path, setPath] = useState(document.path);
  const { busy, error, run } = useAction();
  const moving = action === "move";
  const save = () => run(async () => {
    const result = await submit(
      moving ? `Move ${document.path} to ${path}` : `Delete ${document.path}`,
      [{ action: moving ? "write" : "delete", path: document.path, base_revision: document.revision, ...(moving ? { new_path: path } : {}) }],
      document.may_publish,
    );
    onChanged();
    onClose();
    go(result.status === "proposed" ? `/changes/${result.id}` : moving ? pageUrl(path) : "/recent");
  });
  return (
    <form className="panel" onSubmit={(event) => { event.preventDefault(); void save(); }}>
      {moving ? <label>New path<input value={path} onChange={(event) => setPath(event.target.value)} autoFocus spellCheck={false} /></label>
        : <p>Delete {document.title}? {document.backlinks.length > 0 && `${document.backlinks.length} ${document.backlinks.length === 1 ? "document links" : "documents link"} to it. `}Its history stays, and can restore it.</p>}
      {moving && <p className="quiet">Links to the old path keep working.</p>}
      <div className="actions">
        <button className={moving ? "primary" : "danger"} disabled={busy || (moving && path === document.path)}>
          {document.may_publish ? (moving ? "Move" : "Delete") : moving ? "Propose the move" : "Propose the deletion"}
        </button>
        <button type="button" onClick={onClose}>Cancel</button>
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
    </form>
  );
}
