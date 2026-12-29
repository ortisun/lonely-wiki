import { type ReactNode, useCallback, useContext, useEffect, useState } from "react";

import { type Backlink, type Comment, type Highlighted, type Me, type OutgoingLink, type WikiDocument, post, query, submit } from "./api.ts";
import { PageBody } from "./body.tsx";
import { Comments } from "./comments.tsx";
import { ActionMenu } from "./controls.tsx";
import { DiagramsInPlace, editsInPlace } from "./diagrams/in-place.ts";
import { DiagramView } from "./diagrams/view.tsx";
import { useDocumentView } from "./document-view.tsx";
import { FavoriteButton } from "./favorites.tsx";
import { day, useAction, useApi, useTitle, when } from "./hooks.ts";
import { Icon, KindMark } from "./icons.tsx";
import { agentMark, kindName, relationName } from "./kind-names.ts";
import { useStudy } from "./study.tsx";
import { useMoves } from "./move.tsx";
import { FollowButton } from "./notices.tsx";
import { MyHighlights, PassageLayer } from "./passages.tsx";
import { usePagePresence } from "./page-presence.tsx";
import { Presentation } from "./presentation.tsx";
import { ReadingStats } from "./reading.tsx";
import { ReviewPanel, calendarDay, isDue } from "./review.tsx";
import { editUrl, go, historyUrl, pageUrl } from "./router.tsx";
import { printOnPaper } from "./theme.ts";
import { plural, rich, t } from "./words.ts";

export function DocumentScreen({ path, me, onChanged }: { path: string; me: Me; onChanged: () => void }) {
  const { data, error, reload } = useApi<WikiDocument>(query("/document", { path }));
  const inPlace = useContext(DiagramsInPlace);
  const turn = inPlace?.turn ?? 0;
  // A diagram of this page, or this diagram, was saved in the editor that opens over the page.
  useEffect(() => { if (turn) reload(); }, [turn, reload]);
  const moves = useMoves();
  const study = useStudy();
  const [presenting, present] = useState(false);
  const [panel, setPanel] = useState<"delete" | "review" | null>(null);
  const shown = data?.path === path || data?.path === `${path}.md` || (data && !error) ? data : null;
  const live = usePagePresence(me.name, shown && !me.visitor && !shown.deleted && !presenting &&
    (shown.kind === "page" || shown.kind === "lonely-chart") ? shown.revision : null);
  const canPresent = !!shown && !shown.deleted && shown.kind !== "file";
  const view = useDocumentView(!!shown && !presenting && !error, canPresent, present);
  useTitle(shown?.title ?? path);
  // The wiki counts that the document was opened, and not who opened it.
  const opened = shown && !shown.deleted ? shown.path : null;
  useEffect(() => { if (opened) void post("/read", { path: opened }).catch(() => undefined); }, [opened]);
  // What people said about the document, and what the reader highlighted in it. Both mark the text.
  const said = useApi<Comment[]>(shown && !me.visitor ? query("/comments", { path: shown.path }) : null);
  const highlighted = useApi<Highlighted>(shown?.kind === "page" && !me.visitor ? query("/highlights", { path: shown.path }) : null);
  const [lost, setLost] = useState<readonly number[]>([]);
  const onLost = useCallback((ids: readonly number[]) => setLost((now) => (now.join() === ids.join() ? now : ids)), []);
  if (error) {
    const missing = "status" in error && error.status === 404;
    return (
      <main className="screen">
        <h1>{!missing ? t("The page could not be loaded") : me.visitor ? t("Nothing is published here") : t("This page is not written yet")}</h1>
        <p>{missing ? rich("Nothing is at {path}.", { path: <code>{path}</code> }) : error.message}</p>
        {missing && me.visitor && <p>{rich("If you have access to this wiki, <link>sign in</link>: some pages are not public.", { link: (words) => <a href="/sign-in">{words}</a> })}</p>}
        {missing && me.can.propose && <a className="button primary" href={newUrl(path)}>{t("Write it")}</a>}
      </main>
    );
  }
  if (!shown) return <main className="screen"><p className="quiet">{t("Loading {path}…", { path })}</p></main>;
  const writable = me.can.propose && !shown.deleted;
  // What a diagram written in the page is edited over: the version and the text that the reader has.
  const read = { revision: shown.revision, content: shown.content, mayPublish: shown.may_publish };
  return (
    <main data-expanded={view.expanded} className={`screen document ${shown.kind === "page" ? "" : "wide"}`}>
      {presenting && !shown.deleted && <Presentation page={shown} html={shown.html ?? ""} wiki={me.wiki.name} onClose={() => present(false)} />}
      <article>
        <header className="document-head">
          <div className="document-location"><Crumbs path={shown.path} />{view.controls}</div>
          {view.error && <p className="problem" role="alert">{t("The browser could not switch full screen mode.")}</p>}
          <h1>{shown.title}</h1>
          <p className="byline">
            <span className="kind"><KindMark kind={shown.kind} />{kindName(shown.kind)}</span>
            <span>{rich("Created by {who}, {when}", { who: <><strong>{shown.created_by}</strong>{agentMark(shown.created_by_kind)}</>, when: day(shown.created_at) })}</span>
            {shown.revisions !== 1 && <span>{rich("Last edited by {who}, {when}", { who: <strong>{shown.author}</strong>, when: day(shown.updated_at) })}</span>}
            {(shown.limits?.read || shown.limits?.write) && <span className="limits"><Icon name="lock" size={14} />
              {[shown.limits.read && t("Only some people read this"), shown.limits.write && t("Only some people change this")].filter(Boolean).join(". ")}
              {me.can.manage && <>{" "}<a href="/access">{t("See the rule")}</a></>}</span>}
          </p>
          <div className="toolbar">
            {writable && (inPlace && editsInPlace(shown.kind)
              ? <button onClick={() => inPlace.open({ path: shown.path })}><Icon name="edit" />{t("Edit")}</button>
              : <a className="button" href={editUrl(shown.path)}><Icon name="edit" />{t("Edit")}</a>)}
            {canPresent && <button className="quiet-button present-button" type="button" aria-keyshortcuts="P" title={t("Present") + " (P)"}
              aria-haspopup="dialog" onClick={() => present(true)}><Icon name="present" />{t("Present")}</button>}
            {!me.visitor && <a className="button quiet-button" href={historyUrl(shown.path)}><Icon name="history" />{t("History")}</a>}
            <a className="button quiet-button" href={`/graph?around=${encodeURIComponent(shown.path)}`}><Icon name="graph" />{t("Graph")}</a>
            {!me.visitor && !shown.deleted && <FollowButton path={shown.path} follows={shown.follows} onChanged={reload} />}
            {!me.visitor && !shown.deleted && <FavoriteButton id={shown.id} path={shown.path} />}
            <ActionMenu actions={[
              ...(!me.visitor && !shown.deleted ? [{ label: t("New study note"), icon: "study" as const, run: () => study({ path: shown.path }) }] : []),
              ...(writable && shown.kind === "page" ? [{ label: t("Schedule review"), icon: "calendar" as const, run: () => setPanel("review") }] : []),
              ...(writable && moves ? [{ label: t("Move"), icon: "move" as const, run: () => moves.start({ path: shown.path, current_revision_id: shown.revision }) }] : []),
              { label: t("Print"), icon: "print", run: () => void printOnPaper() },
              ...(writable ? [{ label: t("Delete"), icon: "trash" as const, danger: true, run: () => setPanel("delete") }] : []),
            ]} />
          </div>
          {live.controls}
          {panel === "review" ? <ReviewPanel document={shown} onClose={() => setPanel(null)} onChanged={() => { reload(); onChanged(); }} />
            : panel && <DeletePanel document={shown} onClose={() => setPanel(null)} onChanged={onChanged} />}
          {!shown.deleted && isDue(shown) && shown.review_on && panel !== "review" && (
            <p className="notice">
              {t("This page was to be read again by {day}. It may be out of date.", { day: calendarDay(shown.review_on) })}
              {writable && <> <button onClick={() => setPanel("review")}>{t("I read it again")}</button></>}
            </p>
          )}
          {shown.deleted && <p className="notice">{rich("This document was deleted. Its <link>history</link> can restore it.", { link: (words) => <a href={historyUrl(shown.path)}>{words}</a> })}</p>}
        </header>
        {shown.kind !== "page" ? <div className="sheet"><DiagramView {...shown} />{live.layer}</div>
          : <div className="reading-body">
            {!shown.deleted && <ReadingStats revision={shown.revision} />}
            {me.visitor || shown.deleted ? <PageBody html={withoutTitle(shown)} path={shown.path} links={shown.links} />
              : <PassageLayer path={shown.path} html={withoutTitle(shown)} highlighted={highlighted} said={said} mayComment={me.can.comment} onLost={onLost}>
                <PageBody html={withoutTitle(shown)} path={shown.path} links={shown.links} read={writable ? read : undefined} />
              </PassageLayer>}
            {live.layer}
          </div>}
        {!me.visitor && <Comments path={shown.path} mayComment={me.can.comment && !shown.deleted} said={said} lost={lost} />}
      </article>
      <aside className="margin" aria-label={t("About this document")}>
        <Connections links={shown.links} backlinks={shown.backlinks} />
        {shown.headings && shown.headings.length > 2 && (
          <Section title={t("On this page")}>
            <ul>{shown.headings.map(({ id, text, level }) => <li key={id} data-level={level}><a href={`#${id}`}>{text}</a></li>)}</ul>
          </Section>
        )}
        {highlighted.data && highlighted.data.mine.length > 0 && <Section title={t("Your highlights")}><MyHighlights highlighted={highlighted} /></Section>}
        {shown.kind === "page" && !me.visitor && !shown.deleted && (shown.review_on || writable) && (
          <Section title={t("Review|of a page")}>
            <p>{shown.review_on ? t("Read again by {day}", { day: calendarDay(shown.review_on) }) : <span className="quiet">{t("No day to read it again.")}</span>}</p>
            {writable && <p><button className="quiet-button" aria-expanded={panel === "review"} onClick={() => setPanel(panel === "review" ? null : "review")}>{shown.review_on ? t("Change the day") : t("Set a day")}</button></p>}
          </Section>
        )}
        <Section title={t("History")}>
          <dl className="facts">
            <dt>{t("Created")}</dt><dd>{shown.created_by}{agentMark(shown.created_by_kind)}<br /><span className="quiet">{when(shown.created_at)}</span></dd>
            <dt>{t("Last edited")}</dt><dd>{shown.author}<br /><span className="quiet">{when(shown.updated_at)}</span></dd>
            <dt>{t("Last change")}</dt><dd>{shown.message}</dd>
            {shown.views !== null && <><dt>{t("Opened")}</dt><dd>{plural(shown.views, "{count} time in the last 30 days", "{count} times in the last 30 days")}</dd></>}
          </dl>
          {shown.revisions !== null && <p><a href={historyUrl(shown.path)}>{plural(shown.revisions, "{count} revision", "All {count} revisions")}</a></p>}
        </Section>
        {shown.tags.length > 0 && (
          <Section title={t("Tags")}>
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
    <p className="where" aria-label={t("At {path}", { path })}>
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
  for (const link of links) {
    const group = groups.get(link.relation);
    if (group) group.push(link);
    else groups.set(link.relation, [link]);
  }
  const plain = (relation: string) => Number(["links", "embeds", "draws"].includes(relation));
  const order = [...groups.keys()].sort((a, b) => plain(a) - plain(b));
  return (
    <>
      {order.map((relation) => (
        <Section key={relation} title={relation === "links" ? t("Links to") : relationName(relation)}>
          <ul>{groups.get(relation)?.map(({ target, path, title }) => (
            <li key={target}>{path ? <a href={pageUrl(path)}>{title}</a> : <a className="missing" href={newUrl(target)}>{target}</a>}</li>
          ))}</ul>
        </Section>
      ))}
      <Section title={t("Linked from")}>
        {backlinks.length ? (
          <ul>{backlinks.map(({ path, title, relations }) => {
            const named = relations.filter((one) => one !== "links");
            return <li key={path}><a href={pageUrl(path)}>{title}</a>{named.length > 0 && <span className="quiet"> {named.map(relationName).join(", ").toLowerCase()}</span>}</li>;
          })}</ul>
        ) : <p className="quiet">{t("Nothing links here yet.")}</p>}
      </Section>
    </>
  );
}

function DeletePanel({ document, onClose, onChanged }: { document: WikiDocument; onClose: () => void; onChanged: () => void }) {
  const { busy, error, run } = useAction();
  const save = () => run(async () => {
    const result = await submit(t("Delete {path}", { path: document.path }),
      [{ action: "delete", path: document.path, base_revision: document.revision }], document.may_publish);
    onChanged();
    onClose();
    go(result.status === "proposed" ? `/changes/${result.id}` : "/recent");
  });
  return (
    <form className="panel" onSubmit={(event) => { event.preventDefault(); void save(); }}>
      <p>{t("Delete {title}?", { title: document.title })} {document.backlinks.length > 0 && `${plural(document.backlinks.length, "{count} document links to it.", "{count} documents link to it.")} `}{t("Its history stays, and can restore it.")}</p>
      <div className="actions">
        <button className="danger" disabled={busy}>{document.may_publish ? t("Delete") : t("Propose the deletion")}</button>
        <button type="button" autoFocus onClick={onClose}>{t("Cancel")}</button>
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
    </form>
  );
}
