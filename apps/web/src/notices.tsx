// What a person was told, and what they follow. Someone follows a document, a folder or the
// whole wiki, and reads here what others changed, proposed, decided or commented there.
import { type FormEvent, type ReactNode, useState } from "react";

import { type Following, type Me, type Notice, post } from "./api.ts";
import { type Loaded, useAction, useApi, useTitle, when } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { pageUrl } from "./router.tsx";
import { Field, Form } from "./validation.tsx";
import { plural, rich, t } from "./words.ts";

const strong = (words: ReactNode) => <strong>{words}</strong>;

/** What happened, as a sentence, with the document as the link when there is one. */
function sentence({ kind, by, title, path, more }: Notice): ReactNode {
  const document = path ? <a href={pageUrl(path)}>{title}</a> : title;
  const who = <strong>{by}</strong>;
  switch (kind) {
    case "change": return <>{rich("{who} changed {document}", { who, document })}{more > 0 && ` ${plural(more, "and {count} other document", "and {count} other documents")}`}</>;
    case "review": return <>{title ? rich("{who} proposes a change to {document}", { who, document }) : rich("{who} proposes a change", { who })}{more > 0 && ` ${plural(more, "and {count} other document", "and {count} other documents")}`}</>;
    case "approved": return rich("{who} published your proposal", { who });
    case "rejected": return rich("{who} refused your proposal", { who });
    case "comment": return rich("{who} commented on {document}", { who, document });
    case "reply": return rich("{who} answered your comment on {document}", { who, document });
    case "mention": return rich("{who} mentioned you in a comment on {document}", { who, document });
  }
}

/** The words that came with it: the comment, what the reviewer said, or the message of the change. */
const said = ({ kind, text, note, message }: Notice): string | null => text ?? (kind === "rejected" && note ? note : message);

export function NoticesScreen({ me, notices, onMe }: { me: Me; notices: Loaded<Notice[]>; onMe: (me: Me) => void }) {
  const following = useApi<Following>("/following");
  const [folder, setFolder] = useState("");
  const { busy, error, run } = useAction();
  useTitle(t("Notices"));
  const list = notices.data ?? [];
  const unread = list.filter((one) => !one.read);
  const read = (ids?: number[]) => run(async () => { await post("/notices/read", ids ? { ids } : {}); notices.reload(); });
  const follow = (what: { path?: string; folder?: string }, on: boolean) => run(async () => { await post("/follow", { ...what, on }); following.reload(); });
  const add = (event: FormEvent) => {
    event.preventDefault();
    void follow({ folder }, true).then(() => setFolder(""));
  };
  // The choice shows at once, and goes back when the wiki refuses it.
  const [mailChoice, setMailChoice] = useState(me.mail);
  const mail = (value: "each" | "off") => {
    setMailChoice(value);
    void run(async () => {
      await post("/account/mail", { mail: value }).catch((reason: unknown) => { setMailChoice(me.mail); throw reason; });
      onMe({ ...me, mail: value });
    });
  };
  const wholeWiki = following.data?.folders.includes("") ?? false;
  return (
    <main className="screen">
      <h1>{t("Notices")}</h1>
      {notices.error && <p className="problem" role="alert">{notices.error.message}</p>}
      {error && <p className="problem" role="alert">{error}</p>}
      {notices.data && !list.length && <p>{t("Nobody changed what you follow yet. When someone does, it appears here.")}</p>}
      {unread.length > 0 && <div className="actions"><button disabled={busy} onClick={() => void read()}>{t("Mark all as read")}</button></div>}
      {list.length > 0 && (
        <ul className="notices">
          {list.map((notice) => (
            <li key={notice.id} className={notice.read ? "" : "unread"}>
              <p>{!notice.read && <span className="hidden">{t("Not read:")} </span>}{sentence(notice)}</p>
              {said(notice) && <p className="quiet">{said(notice)}</p>}
              <p className="quiet notice-line">
                <span>{when(notice.created_at)}</span>
                {notice.change_id !== null && <a href={`/changes/${notice.change_id}`}>{notice.kind === "review" ? t("Review it") : t("See the change")}</a>}
                {!notice.read && <button className="quiet-button" disabled={busy} onClick={() => void read([notice.id])}>{t("Mark as read")}</button>}
              </p>
            </li>
          ))}
        </ul>
      )}

      <h2>{t("What you follow")}</h2>
      <p className="quiet">{t("You are told when someone else changes or comments what you follow. A document you create is followed by itself, and the button Follow is on every document.")}</p>
      {following.error && <p className="problem" role="alert">{following.error.message}</p>}
      {following.data && (
        <ul className="following">
          {following.data.folders.map((one) => (
            <li key={`folder:${one}`}>
              <span>{one ? rich("Everything in {folder}", { folder: <code>{one}</code> }) : t("The whole wiki")}</span>
              <button className="quiet-button" disabled={busy} onClick={() => void follow({ folder: one }, false)}>{t("Stop following")}</button>
            </li>
          ))}
          {following.data.documents.map((one) => (
            <li key={one.id}>
              <a href={pageUrl(one.path)}>{one.title}</a>
              <button className="quiet-button" disabled={busy} aria-label={t("Stop following {name}", { name: one.title })} onClick={() => void follow({ path: one.path }, false)}>{t("Stop following")}</button>
            </li>
          ))}
          {!following.data.folders.length && !following.data.documents.length && <li className="quiet">{t("You follow nothing yet.")}</li>}
        </ul>
      )}
      <Form className="row follow-folder" onSubmit={add}>
        <Field label={t("Follow a folder")} required value={folder} onChange={(event) => setFolder(event.target.value)} placeholder={t("concepts")} spellCheck={false} />
        <button disabled={busy}>{t("Follow")}</button>
        {!wholeWiki && <button type="button" disabled={busy} onClick={() => void follow({ folder: "" }, true)}>{t("Follow the whole wiki")}</button>}
      </Form>

      <h2>{t("By email")}</h2>
      {!me.sends_mail ? <p className="quiet">{t("This wiki sends no email. The notices are only here.")}</p>
        : !me.email ? <p className="quiet">{t("Your access has no email. Ask the owner of the wiki to give it one, and the notices you did not read go there.")}</p>
        : (
          <fieldset className="choices">
            <legend>{rich("What you did not read here goes to {email}, gathered in one message.", { email: strong(me.email) })}</legend>
            <label className="choice"><input type="radio" name="mail" checked={mailChoice === "each"} disabled={busy} onChange={() => mail("each")} /> {t("Send me the email")}</label>
            <label className="choice"><input type="radio" name="mail" checked={mailChoice === "off"} disabled={busy} onChange={() => mail("off")} /> {t("Send me no email")}</label>
          </fieldset>
        )}
    </main>
  );
}

/** On a document: follow it, or stop. Whoever follows its folder is told already, and manages that in Notices. */
export function FollowButton({ path, follows, onChanged }: { path: string; follows: { document: boolean; folder: string | null }; onChanged: () => void }) {
  const { busy, run } = useAction();
  if (!follows.document && follows.folder !== null) {
    return (
      <a className="button quiet-button" href="/notices" title={follows.folder ? t("You follow everything in {folder}", { folder: follows.folder }) : t("You follow the whole wiki")}>
        <Bell />{t("Following")}
      </a>
    );
  }
  return (
    <button className="quiet-button" aria-pressed={follows.document} disabled={busy} title={follows.document ? t("Stop following this document") : t("Be told when someone changes or comments this document")}
      onClick={() => void run(async () => { await post("/follow", { path, on: !follows.document }); onChanged(); })}>
      <Bell />{follows.document ? t("Following") : t("Follow")}
    </button>
  );
}

const Bell = () => <Icon name="bell" />;
