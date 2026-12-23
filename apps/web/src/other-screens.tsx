import { KINDS, type Kind, extensionOf, kindOf, isBytes } from "@lonely-wiki/core/kinds";
import { type FormEvent, useState } from "react";

import { type DocumentEntry, type Found, get, post, query, remove } from "./api.ts";
import { useAction, useApi, useSettled, useTitle, when } from "./hooks.ts";
import { agentMark, kindName, roleName } from "./kind-names.ts";
import { newUrl } from "./document.tsx";
import { editUrl, go, pageUrl } from "./router.tsx";
import { calendarDay } from "./review.tsx";
import { templateName, templatesOf } from "./templates.ts";
import { Webhooks } from "./webhooks.tsx";
import { plural, rich, t } from "./words.ts";

export function SearchScreen({ words, meaning }: { words: string; meaning: boolean }) {
  const { data, error } = useApi<Found[]>(words.trim() ? query("/search", { q: words }) : null);
  useTitle(words ? t("Search: {words}", { words }) : t("Search"));
  return (
    <main className="screen">
      <h1>{words ? t("Results for “{words}”", { words }) : t("Search")}</h1>
      {!words.trim() && <p>{rich("Type in the search field. <code>tag:name</code> finds the pages with a tag.", { code: (inside) => <code>{inside}</code> })}</p>}
      {error && <p className="problem" role="alert">{error.message}</p>}
      {words.trim() && data?.length === 0 && <p>{rich("No page or diagram has these words. <link>Write a page about it</link>.", { link: (inside) => <a href={newUrl(words.replace(/tag:\S+/g, "").trim())}>{inside}</a> })}</p>}
      {words.trim() && data && <Results found={data} />}
      {meaning && data && !/(?:^|\s)tag:\S/.test(words) && words.trim().length > 2 && <CloseInMeaning words={words.trim()} known={data.map((one) => one.path)} />}
    </main>
  );
}

/** Documents without the words, found by a model. They come apart, since some are about something else. */
function CloseInMeaning({ words, known }: { words: string; known: readonly string[] }) {
  const settled = useSettled(words);
  const { data, error } = useApi<Found[]>(query("/close", { q: settled }));
  const others = data?.filter((one) => !known.includes(one.path)).slice(0, 5) ?? [];
  if (error) return <p className="quiet" role="status">{error.message}</p>;
  if (!others.length) return null;
  return <section aria-label={t("Close in meaning")}><h2>{t("Close in meaning")}</h2><Results found={others} /></section>;
}

function Results({ found }: { found: readonly Found[] }) {
  return (
    <ul className="results">{found.map((one) => (
      <li key={one.path}>
        <a href={pageUrl(one.path)}>{one.title}</a> <span className="quiet">{one.path}, {kindName(one.kind)}</span>
        {one.snippet && <p><Marked text={one.snippet} /></p>}
      </li>
    ))}</ul>
  );
}

/** The server marks the words it found with two control characters, so no HTML travels. */
function Marked({ text }: { text: string }) {
  return <>{text.split("\u0001").map((piece, index) => {
    const [marked, rest] = piece.split("\u0002");
    return index === 0 || rest === undefined ? piece : <span key={index}><mark>{marked}</mark>{rest}</span>;
  })}</>;
}

export function NewScreen({ suggested, documents }: { suggested: string; documents: readonly DocumentEntry[] }) {
  const [kind, setKind] = useState<Kind>(kindOf(suggested) ?? "page");
  // A template is a document kept in `templates/`. The choice is one of this kind, or the blank document.
  const templates = templatesOf(documents, kind);
  const [chosen, setTemplate] = useState("");
  const template = templates.find((one) => one.path === chosen)?.path ?? "";
  const known = kindOf(suggested);
  const [name, setName] = useState(known ? suggested.slice(0, -extensionOf(suggested).length) : suggested);
  const [wanted, setExtension] = useState(extensionOf(suggested));
  // An image and a file have several formats, and the name says which. The other kinds have one.
  const extensions = KINDS.find((one) => one.kind === kind)?.extensions ?? [];
  const extension = isBytes(kind) && extensions.includes(wanted) ? wanted : extensions[0];
  const { error, run, busy } = useAction();
  useTitle(t("New document"));
  const path = `${name.trim().replace(/^\/+/, "")}${extension}`;
  const create = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const exists = await get<{ deleted: boolean }>(query("/document", { path })).then((found) => !found.deleted, () => false);
      if (exists) throw new Error(t("There is already a document at {path}.", { path }));
      go(`${editUrl(path)}${template ? `?from=${encodeURIComponent(template)}` : ""}`);
    });
  };
  return (
    <main className="screen">
      <h1>{t("New document")}</h1>
      <form className="stack" onSubmit={create}>
        <fieldset>
          <legend>{t("Kind")}</legend>
          {KINDS.map((one) => (
            <label className="choice" key={one.kind}><input type="radio" name="kind" checked={kind === one.kind} onChange={() => setKind(one.kind)} /> {kindName(one.kind)}</label>
          ))}
        </fieldset>
        {isBytes(kind) && <label>{t("Format")}<select value={extension} onChange={(event) => setExtension(event.target.value)}>{extensions.map((one) => <option key={one}>{one}</option>)}</select></label>}
        {templates.length > 0 && (
          <label>{t("Start from")}
            <select value={template} onChange={(event) => setTemplate(event.target.value)}>
              <option value="">{t("A blank document")}</option>
              {templates.map((one) => <option key={one.path} value={one.path}>{t("The template {name}", { name: templateName(one.path) })}</option>)}
            </select>
          </label>
        )}
        <label>{t("Name, with its folder")}
          <input required value={name} onChange={(event) => setName(event.target.value)} placeholder={t("payments/Authorization")} autoFocus spellCheck={false} />
        </label>
        {name.trim() && <p className="quiet">{rich("It will be at {path}.", { path: <code>{path}</code> })}</p>}
        {template && <p className="quiet">{rich("It starts with the content of <link>{template}</link>. Where the template asks, it gets the name of the new document, today and your name.", { template, link: (words) => <a href={pageUrl(template)}>{words}</a> })}</p>}
        <div className="actions"><button className="primary" disabled={busy || !name.trim()}>{t("Start writing")}</button></div>
        {error && <p className="problem" role="alert">{error}</p>}
      </form>
    </main>
  );
}

interface Upkeep {
  mirror: string;
  meaning: string;
  mail: string;
  missing: { target: string; wanted_by: number; sources: string[] }[];
  comments: { id: number; path: string; title: string; author: string; text: string; created_at: string; replies: number }[];
  unlinked: { path: string; title: string; kind: Kind }[];
  /** The pages whose day of review passed or comes within two weeks. `days` is negative for a day that passed. */
  review: { path: string; title: string; review_on: string; days: number }[];
  /** What nobody changed in a year and that no day of review covers. */
  old: { path: string; title: string; days: number }[];
  reading: { since: string | null; most: { path: string; title: string; views: number }[]; unopened: { path: string; title: string }[] | null };
}

/** How far the day of a review is. */
const due = (days: number): string => (days < 0 ? plural(-days, "{count} day late", "{count} days late") : days === 0 ? t("today") : plural(days, "in {count} day", "in {count} days"));

export function UpkeepScreen() {
  const { data, error } = useApi<Upkeep>("/upkeep");
  useTitle(t("Upkeep"));
  return (
    <main className="screen">
      <h1>{t("Upkeep")}</h1>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data?.mirror && <p className="problem" role="alert">{t("The copy of the wiki in git is behind. It is tried again after the next change.")} {data.mirror}</p>}
      {data?.meaning && <p className="problem" role="alert">{t("The search by meaning is behind. It is tried again after the next change.")} {data.meaning}</p>}
      {data?.mail && <p className="problem" role="alert">{t("The email of the wiki is not going out. It is tried again within a minute.")} {data.mail}</p>}
      {data && <>
        <h2>{t("To read again")}</h2>
        {data.review.length ? <ul className="results">{data.review.map(({ path, title, review_on, days }) => (
          <li key={path}><a href={pageUrl(path)}>{title}</a> <span className={days < 0 ? "late" : "quiet"}>{due(days)}</span> <span className="quiet">{calendarDay(review_on)}</span></li>
        ))}</ul> : <p className="quiet">{t("No page waits to be read again. A page names its day under Review, beside its text.")}</p>}
        <h2>{t("Not changed in a year")}</h2>
        {data.old.length ? <ul className="results">{data.old.map(({ path, title, days }) => (
          <li key={path}><a href={pageUrl(path)}>{title}</a> <span className="quiet">{plural(days, "{count} day", "{count} days")}</span></li>
        ))}</ul> : <p className="quiet">{t("Everything was changed within a year, or has a day to be read again.")}</p>}
        <h2>{t("Open comments")}</h2>
        {data.comments.length ? <ul className="results">{data.comments.map((one) => (
          <li key={one.id}><a href={`${pageUrl(one.path)}#comment-${one.id}`}>{one.title}</a> <span className="quiet">{one.author}, {when(one.created_at)}{one.replies > 0 && `, ${plural(one.replies, "{count} answer", "{count} answers")}`}</span><p>{one.text}</p></li>
        ))}</ul> : <p className="quiet">{t("No comment waits for an answer.")}</p>}
        <h2>{t("Linked, and not written")}</h2>
        {data.missing.length ? (
          <ul className="results">{data.missing.map(({ target, sources }) => (
            <li key={target}><a className="missing" href={newUrl(target)}>{target}</a> {rich("<quiet>wanted by</quiet> {pages}", {
              quiet: (words) => <span className="quiet">{words}</span>,
              pages: sources.map((path, index) => <span key={path}>{index > 0 && ", "}<a href={pageUrl(path)}>{path}</a></span>),
            })}</li>
          ))}</ul>
        ) : <p className="quiet">{t("Every link finds its document.")}</p>}
        <h2>{t("Nothing links to these")}</h2>
        {data.unlinked.length ? <ul className="results">{data.unlinked.map(({ path, title }) => <li key={path}><a href={pageUrl(path)}>{title}</a> <span className="quiet">{path}</span></li>)}</ul>
          : <p className="quiet">{t("Every document has a link to it.")}</p>}
        <h2>{t("Opened most, in the last 30 days")}</h2>
        {data.reading.most.length ? <ol className="results counted">{data.reading.most.map(({ path, title, views }) => (
          <li key={path}><a href={pageUrl(path)}>{title}</a> <span className="quiet">{plural(views, "{count} time", "{count} times")}</span></li>
        ))}</ol> : <p className="quiet">{t("Nobody opened a document in the last 30 days.")}</p>}
        <h2>{t("Not opened in 90 days")}</h2>
        {data.reading.unopened === null ? <p className="quiet">{data.reading.since
          ? t("The wiki counts since {day}. This list starts after 90 days of counting.", { day: calendarDay(data.reading.since) }) : t("The wiki counted nothing yet. This list starts after 90 days of counting.")}</p>
          : data.reading.unopened.length ? <ul className="results">{data.reading.unopened.map(({ path, title }) => <li key={path}><a href={pageUrl(path)}>{title}</a> <span className="quiet">{path}</span></li>)}</ul>
            : <p className="quiet">{t("Every document was opened in the last 90 days.")}</p>}
        <p className="quiet">{t("The wiki counts how many times a document was opened, and never who opened it.")}</p>
      </>}
    </main>
  );
}

interface Access {
  principals: { id: number; name: string; kind: "person" | "agent"; role: string; email: string | null; has_password: boolean; second_factor: boolean; publish_under: string[]; created_at: string; revoked_at: string | null; last_call: string | null }[];
  /** Whether anyone who opens the address reads the wiki. */
  visitors: boolean;
  closed: { id: number; folder: string; readers: number[] }[];
  calls: { id: number; name: string; tool: string; input: string; failed: boolean; created_at: string }[];
}

const ROLE_WORDS: Record<string, string> = { reader: t("reads"), proposer: t("reads and proposes"), editor: t("reads, publishes and reviews"), owner: t("does everything") };

export function AccessScreen({ provider, sendsMail }: { provider: boolean; sendsMail: boolean }) {
  const { data, error, reload } = useApi<Access>("/access");
  const [kind, setKind] = useState<"agent" | "person">("agent");
  const [name, setName] = useState("");
  const [role, setRole] = useState("proposer");
  const [folders, setFolders] = useState("");
  const [email, setEmail] = useState("");
  const [made, setMade] = useState<{ name: string; token: string; kind: string; sent?: string; notSent?: string } | null>(null);
  const [send, setSend] = useState(true);
  const { busy, error: failure, run } = useAction();
  useTitle(t("Access"));
  const roles = kind === "agent" ? ["reader", "proposer"] : ["reader", "proposer", "editor"];
  const create = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const mailed = sendsMail && send && kind === "person" && email.trim() !== "";
      const result = await post<{ token: string; sent?: boolean; mail_problem?: string }>("/access", {
        name, kind, role, publish_under: role === "proposer" ? folders.split(",").map((one) => one.trim()).filter(Boolean) : [],
        ...(kind === "person" && email.trim() ? { email } : {}), ...(mailed ? { send: true } : {}),
      });
      setMade({ name, token: result.token, kind, ...(result.sent ? { sent: email.trim() } : {}), ...(result.mail_problem ? { notSent: result.mail_problem } : {}) });
      setName("");
      setEmail("");
      reload();
    });
  };
  return (
    <main className="screen wide-screen">
      <h1>{t("Access")}</h1>
      {made && (
        <div className="panel" role="status">
          {made.sent && <p>{t("The address went to {email}. It is also here, this once.", { email: made.sent })}</p>}
          {made.notSent && <p className="problem">{t("The email was not sent: {problem} Give the address to {name} yourself.", { problem: made.notSent, name: made.name })}</p>}
          <p>{t("Copy this now. The wiki keeps only a fingerprint of it, and cannot show it again.")}</p>
          <pre className="source">{made.kind === "agent"
            ? `claude mcp add --transport http lonely-wiki ${location.origin}/mcp --header "Authorization: Bearer ${made.token}"`
            : `${location.origin}/sign-in#${made.token}`}</pre>
          <p className="quiet">{made.kind === "agent" ? t("It connects Claude Code as {name}. Another client needs the address and the header.", { name: made.name }) : t("Send it only to {name}. Whoever opens it signs in as {name}, until {name} chooses a password.", { name: made.name })}</p>
          <button onClick={() => setMade(null)}>{t("I copied it")}</button>
        </div>
      )}
      <form className="panel stack" onSubmit={create}>
        <h2>{t("Give access")}</h2>
        <div className="row">
          <label>{t("To")}<select value={kind} onChange={(event) => { setKind(event.target.value as "agent"); setRole("proposer"); }}><option value="agent">{t("An agent")}</option><option value="person">{t("A person")}</option></select></label>
          <label>{t("Name")}<input required maxLength={80} value={name} onChange={(event) => setName(event.target.value)} placeholder={kind === "agent" ? "claude-code" : t("Name of the person")} /></label>
          <label>{t("Role")}<select value={role} onChange={(event) => setRole(event.target.value)}>{roles.map((one) => <option key={one} value={one}>{roleName(one)}: {ROLE_WORDS[one]}</option>)}</select></label>
        </div>
        {role === "proposer" && <label>{t("Folders where it publishes without a review")}<input value={folders} onChange={(event) => setFolders(event.target.value)} placeholder={t("None. For example: drafts, meetings")} spellCheck={false} /></label>}
        {kind === "person" && <label>{t("Email to sign in with")}<input type="email" value={email} onChange={(event) => setEmail(event.target.value)} placeholder={provider ? t("The one they have at the identity provider") : t("Needed to choose a password")} /></label>}
        {kind === "person" && sendsMail && email.trim() !== "" && <label className="choice"><input type="checkbox" checked={send} onChange={(event) => setSend(event.target.checked)} /> {t("Send the address to sign in to this email")}</label>}
        <div className="actions"><button className="primary" disabled={busy}>{t("Create the access")}</button></div>
        {failure && <p className="problem" role="alert">{failure}</p>}
      </form>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data && <>
        <div className="scroll-x"><table className="list">
          <thead><tr><th>{t("Name")}</th><th>{t("May")}</th><th>{t("Publishes alone in")}</th><th>{t("Signs in as")}</th><th>{t("Last call of a tool")}</th><th><span className="hidden">{t("Actions")}</span></th></tr></thead>
          <tbody>{data.principals.map((one) => (
            <tr key={one.id} className={one.revoked_at ? "quiet" : ""}>
              <td>{one.name}{one.kind === "agent" && <span className="quiet">{agentMark(one.kind)}</span>}</td>
              <td>{one.revoked_at ? t("revoked {when}", { when: when(one.revoked_at) }) : ROLE_WORDS[one.role]}</td>
              <td>{one.role === "editor" || one.role === "owner" ? t("everywhere") : one.publish_under.join(", ") || t("nowhere")}</td>
              <td>{one.kind === "person" && !one.revoked_at && (one.role === "owner" && !provider ? one.email ?? <a href="/account">{t("Choose a password")}</a>
                : <EmailOf key={one.email} id={one.id} name={one.name} email={one.email ?? ""} onChanged={reload} />)}
                {one.second_factor && !one.revoked_at && <div className="quiet">{t("Second factor on")}</div>}</td>
              <td className="date">{one.last_call ? when(one.last_call) : t("never")}</td>
              <td>{!one.revoked_at && one.role !== "owner" && <div className="actions">
                {one.kind === "person" && <button disabled={busy} title={one.second_factor ? t("Ends the sessions, the password and the second factor, and gives a new address to sign in") : t("Ends the sessions and the password, and gives a new address to sign in")} onClick={() => void run(async () => {
                  // With an email and a wiki that sends it, the new address goes to the person at once.
                  const mailed = sendsMail && Boolean(one.email);
                  const { token, sent, mail_problem } = await post<{ token: string; sent?: boolean; mail_problem?: string }>(`/access/${one.id}/renew`, mailed ? { send: true } : {});
                  setMade({ name: one.name, token, kind: one.kind, ...(sent && one.email ? { sent: one.email } : {}), ...(mail_problem ? { notSent: mail_problem } : {}) });
                  scrollTo({ top: 0 });
                  reload();
                })}>{one.has_password ? t("Reset the password") : t("New address")}</button>}
                <button disabled={busy} onClick={() => void run(async () => { await remove(`/access/${one.id}`); reload(); })}>{t("Revoke")}</button>
              </div>}</td>
            </tr>
          ))}</tbody>
        </table></div>
        <Visitors on={data.visitors} onChanged={reload} />
        <ClosedFolders access={data} onChanged={reload} />
        <Webhooks />
        <h2>{t("What the agents did")}</h2>
        {data.calls.length ? <div className="scroll-x"><table className="list">
          <thead><tr><th>{t("When")}</th><th>{t("Agent")}</th><th>{t("Tool")}</th><th>{t("Asked")}</th></tr></thead>
          <tbody>{data.calls.map((call) => (
            <tr key={call.id}><td className="date">{when(call.created_at)}</td><td>{call.name}</td><td>{call.tool}{call.failed && <span className="problem"> {t("refused")}</span>}</td><td><code className="clip">{call.input}</code></td></tr>
          ))}</tbody>
        </table></div> : <p className="quiet">{t("No agent called a tool yet. The last 100 calls appear here.")}</p>}
      </>}
    </main>
  );
}

function EmailOf({ id, name, email, onChanged }: { id: number; name: string; email: string; onChanged: () => void }) {
  const [value, setValue] = useState<string | null>(null);
  const { busy, error, run } = useAction();
  if (value === null) return <>{email} <button onClick={() => setValue(email)}>{email ? t("Change|verb") : t("Give an email")}</button></>;
  return (
    <form className="actions" onSubmit={(event) => { event.preventDefault(); void run(async () => { await post(`/access/${id}/email`, { email: value }); setValue(null); onChanged(); }); }}>
      <input type="email" aria-label={t("Email of {name}", { name })} value={value} autoFocus onChange={(event) => setValue(event.target.value)} />
      <button disabled={busy}>{t("Save")}</button><button type="button" className="quiet-button" onClick={() => setValue(null)}>{t("Cancel")}</button>
      {error && <p className="problem" role="alert">{error}</p>}
    </form>
  );
}

/** A public wiki, or one for the people with access. */
function Visitors({ on, onChanged }: { on: boolean; onChanged: () => void }) {
  const { busy, error, run } = useAction();
  return (
    <section aria-label={t("Visitors")}>
      <h2>{t("Visitors")}</h2>
      <p>{on ? t("This wiki is public. Anyone who has its address reads what is published, except the closed folders.")
        : t("Only the people and agents with access read this wiki.")}</p>
      <p className="quiet">{t("A visitor sees the pages, the diagrams, the search and the graph, with the names of who created each page and who changed it last. They do not see the history, the comments or the proposals.")}</p>
      <div className="actions"><button disabled={busy} onClick={() => void run(async () => { await post("/visitors", { on: !on }); onChanged(); })}>{on ? t("Close it to visitors") : t("Let anyone read it")}</button></div>
      {error && <p className="problem" role="alert">{error}</p>}
    </section>
  );
}

/** Everyone reads every folder, except the ones closed here. */
function ClosedFolders({ access, onChanged }: { access: Access; onChanged: () => void }) {
  const [folder, setFolder] = useState("");
  const [readers, setReaders] = useState<readonly number[]>([]);
  const { busy, error, run } = useAction();
  const others = access.principals.filter((one) => !one.revoked_at && one.role !== "owner");
  const names = (ids: readonly number[]) => others.filter((one) => ids.includes(one.id)).map((one) => one.name).join(", ");
  const editing = access.closed.some((one) => one.folder === folder);
  const save = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => { await post("/closed", { folder, readers }); setFolder(""); setReaders([]); onChanged(); });
  };
  return (
    <section aria-label={t("Closed folders")}>
      <h2>{t("Closed folders")}</h2>
      <p>{t("Everyone who reads the wiki reads every folder, except the ones closed here. The owner reads all of them, and a visitor none.")}</p>
      {access.closed.length > 0 && <div className="scroll-x"><table className="list">
        <thead><tr><th>{t("Folder")}</th><th>{t("Who reads it")}</th><th><span className="hidden">{t("Actions")}</span></th></tr></thead>
        <tbody>{access.closed.map((one) => (
          <tr key={one.id}><td><code>{one.folder}</code></td><td>{[t("the owner"), names(one.readers)].filter(Boolean).join(", ")}</td>
            <td><div className="actions">
              <button disabled={busy} onClick={() => { setFolder(one.folder); setReaders(one.readers); }}>{t("Change|verb")}</button>
              <button disabled={busy} onClick={() => void run(async () => { await remove(`/closed/${one.id}`); onChanged(); })}>{t("Open to everyone")}</button>
            </div></td></tr>
        ))}</tbody>
      </table></div>}
      <form className="panel stack" onSubmit={save}>
        <label>{t("Folder to close")}<input required value={folder} onChange={(event) => setFolder(event.target.value)} placeholder={t("people/salaries")} spellCheck={false} /></label>
        {others.length > 0 && <fieldset><legend>{t("Who reads it, besides the owner")}</legend>
          {others.map((one) => (
            <label className="choice" key={one.id}><input type="checkbox" checked={readers.includes(one.id)}
              onChange={(event) => setReaders(event.target.checked ? [...readers, one.id] : readers.filter((id) => id !== one.id))} /> {one.name}{one.kind === "agent" && <span className="quiet">{t("(agent)")}</span>}</label>
          ))}
        </fieldset>}
        <div className="actions"><button disabled={busy}>{editing ? t("Save who reads it") : t("Close the folder")}</button></div>
        {error && <p className="problem" role="alert">{error}</p>}
      </form>
    </section>
  );
}
