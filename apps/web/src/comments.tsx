import { type FormEvent, useState } from "react";

import { type Comment, post, remove } from "./api.ts";
import { PageBody } from "./body.tsx";
import { type Loaded, useAction, when } from "./hooks.ts";
import { agentMark } from "./kind-names.ts";
import { MentionArea } from "./mention-area.tsx";
import { excerpt, showMark } from "./passages.tsx";
import { t } from "./words.ts";

/**
 * The conversations about a document, the open ones first and the resolved ones folded. `lost`
 * has the conversations about words that are no longer in the page.
 */
export function Comments({ path, mayComment, said, lost }: { path: string; mayComment: boolean; said: Loaded<Comment[]>; lost: readonly number[] }) {
  const { data, error, reload } = said;
  const first = data?.filter((one) => one.parent === null) ?? [];
  const open = first.filter((one) => !one.resolved_at);
  const resolved = first.filter((one) => one.resolved_at);
  const thread = (one: Comment) => <Thread key={one.id} path={path} first={one} lost={lost.includes(one.id)} replies={data?.filter((reply) => reply.parent === one.id) ?? []} mayComment={mayComment} onChanged={reload} />;
  if (!data && !error) return null;
  return (
    <section className="comments" aria-label={t("Comments")}>
      <h2>{t("Comments")}</h2>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {open.map(thread)}
      {mayComment && <Write label={t("Comment on this document")} path={path} onSent={reload} />}
      {resolved.length > 0 && <details><summary>{t("{count} resolved", { count: resolved.length })}</summary>{resolved.map(thread)}</details>}
    </section>
  );
}

function Thread({ path, first, lost, replies, mayComment, onChanged }: { path: string; first: Comment; lost: boolean; replies: readonly Comment[]; mayComment: boolean; onChanged: () => void }) {
  const [answering, setAnswering] = useState(false);
  const { busy, error, run } = useAction();
  return (
    <div className="thread" id={`comment-${first.id}`}>
      {first.passage && (
        <blockquote className="about">
          {excerpt(first.passage.quote, 240)}
          {!first.resolved_at && (lost ? <span className="quiet">{t("These words are no longer in the page.")}</span>
            : <button className="quiet-button" onClick={() => showMark(`[data-comments~="${first.id}"]`)}>{t("Show in the page")}</button>)}
        </blockquote>
      )}
      {[first, ...replies].map((one) => (
        <article key={one.id} className={one.parent ? "reply" : ""}>
          <p className="quiet"><strong>{one.author}</strong>{agentMark(one.author_kind)}, {when(one.created_at)}
            {one.may_remove && <button className="quiet-button" disabled={busy} onClick={() => void run(async () => { await remove(`/comments/${one.id}`); onChanged(); })}>{t("Remove")}</button>}</p>
          <PageBody html={one.html} />
        </article>
      ))}
      {first.resolved_at && <p className="quiet">{t("Resolved by {name}, {when}", { name: first.resolved_by ?? "", when: when(first.resolved_at) })}</p>}
      {answering ? <Write label={t("Answer {author}", { author: first.author })} path={path} replyTo={first.id} onSent={() => { setAnswering(false); onChanged(); }} onCancel={() => setAnswering(false)} /> : (
        <div className="actions">
          {mayComment && <button onClick={() => setAnswering(true)}>{t("Answer")}</button>}
          {first.may_resolve && <button disabled={busy} onClick={() => void run(async () => { await post(`/comments/${first.id}/resolve`, { resolved: !first.resolved_at }); onChanged(); })}>{first.resolved_at ? t("Open again") : t("Resolve")}</button>}
        </div>
      )}
      {error && <p className="problem" role="alert">{error}</p>}
    </div>
  );
}

function Write({ label, path, replyTo, onSent, onCancel }: { label: string; path: string; replyTo?: number; onSent: () => void; onCancel?: () => void }) {
  const [text, setText] = useState("");
  const { busy, error, run } = useAction();
  const send = (event?: FormEvent) => {
    event?.preventDefault();
    if (text.trim()) void run(async () => { await post("/comments", { path, text, reply_to: replyTo ?? null }); setText(""); onSent(); });
  };
  return (
    <form className="write" onSubmit={send}>
      <label>{label}<MentionArea rows={3} value={text} maxLength={10_000} autoFocus={Boolean(replyTo)} placeholder={t("Markdown, [[links]], and @ to mention a person")} onChange={setText}
        onKeyDown={(event) => { if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) send(); }} /></label>
      <div className="actions">
        <button disabled={busy || !text.trim()}>{replyTo ? t("Answer") : t("Comment")}</button>
        {onCancel && <button type="button" className="quiet-button" onClick={onCancel}>{t("Cancel")}</button>}
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
    </form>
  );
}
