import { KINDS, type Kind, extensionOf, kindOf, isBytes } from "@lonely-wiki/core/kinds";
import { type FormEvent, useState } from "react";

import { type DocumentEntry, type Found, get, post, query, remove } from "./api.ts";
import { Picker } from "./controls.tsx";
import { newUrl } from "./document.tsx";
import { useAction, useApi, useSettled, useTitle, when } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { KindChoices } from "./kind-choices.tsx";
import { agentMark, kindName, roleName } from "./kind-names.ts";
import { calendarDay } from "./review.tsx";
import { editUrl, go, pageUrl } from "./router.tsx";
import { type Group, Groups, type Rule, Rules } from "./rules.tsx";
import { templateName, templatesOf } from "./templates.ts";
import { Field, Form, useIssue } from "./validation.tsx";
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

const formats: Record<string, string> = {
  ".pdf": "PDF", ".docx": "Microsoft Word", ".xlsx": "Microsoft Excel", ".pptx": "Microsoft PowerPoint",
  ".odt": "OpenDocument Text", ".ods": "OpenDocument Spreadsheet", ".odp": "OpenDocument Presentation",
  ".csv": "CSV", ".txt": t("Plain text"), ".zip": "ZIP",
  ".png": "PNG", ".jpg": "JPEG", ".jpeg": "JPEG", ".webp": "WebP", ".gif": "GIF",
};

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
  const { error, run, busy, clear } = useAction();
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
      <Form className="stack new-document" onChange={clear} onSubmit={create}>
        <KindChoices value={kind} onChange={setKind} />
        {isBytes(kind) && <Picker label={t("Format")} value={extension ?? ""} onChange={setExtension}
          options={extensions.map((one) => ({ value: one, label: one, detail: formats[one], icon: kind === "image" ? "image" : "file" }))} />}
        {templates.length > 0 && <Picker label={t("Start from")} value={template} onChange={setTemplate}
          options={[{ value: "", label: t("A blank document"), icon: "file" },
            ...templates.map((one) => ({ value: one.path, label: t("The template {name}", { name: templateName(one.path) }), detail: one.path, icon: "note" as const }))]} />}
        <NameField name={name} extension={extension ?? ""} onChange={setName} />
        {name.trim() && <p className="quiet">{rich("It will be at {path}.", { path: <code>{path}</code> })}</p>}
        {template && <p className="quiet">{rich("It starts with the content of <link>{template}</link>. Where the template asks, it gets the name of the new document, today and your name.", { template, link: (words) => <a href={pageUrl(template)}>{words}</a> })}</p>}
        <div className="actions"><button className="primary" disabled={busy}>{isBytes(kind) ? t("Choose a file") : t("Start writing")}<Icon name="move" /></button></div>
        {error && <p className="problem" role="alert">{error}</p>}
      </Form>
    </main>
  );
}

function NameField({ name, extension, onChange }: { name: string; extension: string; onChange: (name: string) => void }) {
  const { input, issue } = useIssue({ value: name, required: true });
  return <div><label>{t("Name, with its folder")}
    <span className="path-field"><Icon name="folder" /><input {...input} required value={name} onChange={(event) => onChange(event.target.value)}
      placeholder={t("payments/Authorization")} autoFocus spellCheck={false} /><code>{extension}</code></span>
  </label>{issue}</div>;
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
  closed: Rule[];
  groups: Group[];
  calls: { id: number; name: string; tool: string; input: string; failed: boolean; created_at: string }[];
}

const ROLE_WORDS: Record<string, string> = { reader: t("reads"), proposer: t("reads and proposes"), editor: t("reads, publishes and reviews"), owner: t("does everything") };

function AccessInstructions({ kind, name, token, mcp }: { kind: string; name: string; token: string; mcp: boolean }) {
  if (kind === "person") return <>
    <pre className="source">{location.origin}/sign-in#{token}</pre>
    <p className="quiet">{t("Send it only to {name}. Whoever opens it signs in as {name}, until {name} chooses a password.", { name })}</p>
  </>;
  if (!mcp) return <>
    <pre className="source">{token}</pre>
    <p className="quiet">{t("Use this token as a Bearer token for the wiki API.")}</p>
  </>;
  return <>
    <pre className="source">{`claude mcp add --transport http lonely-wiki ${location.origin}/mcp --header "Authorization: Bearer ${token}"`}</pre>
    <p className="quiet">{t("It connects Claude Code as {name}. Another client needs the address and the header.", { name })}</p>
  </>;
}

export function AccessScreen({ provider, sendsMail, mcp }: { provider: boolean; sendsMail: boolean; mcp: boolean }) {
  const { data, error, reload } = useApi<Access>("/access");
  const [kind, setKind] = useState<"agent" | "person">(mcp ? "agent" : "person");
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
          <AccessInstructions {...made} mcp={mcp} />
          <button onClick={() => setMade(null)}>{t("I copied it")}</button>
        </div>
      )}
      <Form className="panel stack" onSubmit={create}>
        <h2>{t("Give access")}</h2>
        {kind === "agent" && <p className="quiet">
          {mcp ? t("MCP endpoint for agents: {url}", { url: location.origin + "/mcp" })
            : t("MCP is disabled. Set WIKI_MCP_ENABLED=1 and restart the wiki to enable it. Agents can still use the wiki API.")}
        </p>}
        <div className="row">
          <Picker label={t("To")} value={kind} onChange={(value) => { setKind(value === "person" ? "person" : "agent"); setRole("proposer"); }}
            options={[{ value: "agent", label: t("An agent"), icon: "assistant" }, { value: "person", label: t("A person"), icon: "person" }]} />
          <Field label={t("Name")} required maxLength={80} value={name} onChange={(event) => setName(event.target.value)} placeholder={kind === "agent" ? "claude-code" : t("Name of the person")} />
          <Picker label={t("Role")} value={role} onChange={setRole}
            options={roles.map((one) => ({ value: one, label: roleName(one), detail: ROLE_WORDS[one], icon: one === "editor" ? "edit" : one === "reader" ? "eye" : "review" }))} />
        </div>
        {role === "proposer" && <label>{t("Folders where it publishes without a review")}<input value={folders} onChange={(event) => setFolders(event.target.value)} placeholder={t("None. For example: drafts, meetings")} spellCheck={false} /></label>}
        {kind === "person" && <Field label={t("Email to sign in with")} type="email" value={email} onChange={(event) => setEmail(event.target.value)} placeholder={provider ? t("The one they have at the identity provider") : t("Needed to choose a password")} />}
        {kind === "person" && sendsMail && email.trim() !== "" && <label className="choice"><input type="checkbox" checked={send} onChange={(event) => setSend(event.target.checked)} /> {t("Send the address to sign in to this email")}</label>}
        <div className="actions"><button className="primary" disabled={busy}>{t("Create the access")}</button></div>
        {failure && <p className="problem" role="alert">{failure}</p>}
      </Form>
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
        <Groups people={data.principals} groups={data.groups} onChanged={reload} />
        <Rules people={data.principals} groups={data.groups} rules={data.closed} onChanged={reload} />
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
    <Form className="actions" onSubmit={(event) => { event.preventDefault(); void run(async () => { await post(`/access/${id}/email`, { email: value }); setValue(null); onChanged(); }); }}>
      <Field type="email" aria-label={t("Email of {name}", { name })} value={value} autoFocus onChange={(event) => setValue(event.target.value)} />
      <button disabled={busy}>{t("Save")}</button><button type="button" className="quiet-button" onClick={() => setValue(null)}>{t("Cancel")}</button>
      {error && <p className="problem" role="alert">{error}</p>}
    </Form>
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
