import { KINDS, type Kind, extensionOf, kindOf } from "@lonely-wiki/core/kinds";
import { type FormEvent, useState } from "react";

import { type Found, type Me, get, post, query, remove } from "./api.ts";
import { useAction, useApi, useSettled, useTitle, when } from "./hooks.ts";
import { kindName } from "./kind-names.ts";
import { newUrl } from "./document.tsx";
import { editUrl, go, pageUrl } from "./router.tsx";

export function SearchScreen({ words, meaning }: { words: string; meaning: boolean }) {
  const { data, error } = useApi<Found[]>(words.trim() ? query("/search", { q: words }) : null);
  useTitle(words ? `Search: ${words}` : "Search");
  return (
    <main className="screen">
      <h1>{words ? <>Results for “{words}”</> : "Search"}</h1>
      {!words.trim() && <p>Type in the search field. <code>tag:name</code> finds the pages with a tag.</p>}
      {error && <p className="problem" role="alert">{error.message}</p>}
      {words.trim() && data?.length === 0 && <p>No page or diagram has these words. <a href={newUrl(words.replace(/tag:\S+/g, "").trim())}>Write a page about it</a>.</p>}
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
  return <section aria-label="Close in meaning"><h2>Close in meaning</h2><Results found={others} /></section>;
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

export function NewScreen({ suggested }: { suggested: string }) {
  const [kind, setKind] = useState<Kind>(kindOf(suggested) ?? "page");
  const known = kindOf(suggested);
  const [name, setName] = useState(known ? suggested.slice(0, -extensionOf(suggested).length) : suggested);
  const [extension, setExtension] = useState(kind === "image" ? extensionOf(suggested) : ".png");
  const { error, run, busy } = useAction();
  useTitle("New document");
  const path = `${name.trim().replace(/^\/+/, "")}${kind === "image" ? extension : KINDS.find((one) => one.kind === kind)?.extensions[0]}`;
  const create = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const exists = await get<{ deleted: boolean }>(query("/document", { path })).then((found) => !found.deleted, () => false);
      if (exists) throw new Error(`There is already a document at ${path}.`);
      go(editUrl(path));
    });
  };
  return (
    <main className="screen">
      <h1>New document</h1>
      <form className="stack" onSubmit={create}>
        <fieldset>
          <legend>Kind</legend>
          {KINDS.map((one) => (
            <label className="choice" key={one.kind}><input type="radio" name="kind" checked={kind === one.kind} onChange={() => setKind(one.kind)} /> {one.label}</label>
          ))}
        </fieldset>
        {kind === "image" && <label>Format<select value={extension} onChange={(event) => setExtension(event.target.value)}>{KINDS.find((one) => one.kind === "image")?.extensions.map((one) => <option key={one}>{one}</option>)}</select></label>}
        <label>Name, with its folder
          <input required value={name} onChange={(event) => setName(event.target.value)} placeholder="payments/Authorization" autoFocus spellCheck={false} />
        </label>
        {name.trim() && <p className="quiet">It will be at <code>{path}</code>.</p>}
        <div className="actions"><button className="primary" disabled={busy || !name.trim()}>Start writing</button></div>
        {error && <p className="problem" role="alert">{error}</p>}
      </form>
    </main>
  );
}

interface Upkeep {
  mirror: string;
  meaning: string;
  missing: { target: string; wanted_by: number; sources: string[] }[];
  comments: { id: number; path: string; title: string; author: string; text: string; created_at: string; replies: number }[];
  unlinked: { path: string; title: string; kind: Kind }[];
}

export function UpkeepScreen() {
  const { data, error } = useApi<Upkeep>("/upkeep");
  useTitle("Upkeep");
  return (
    <main className="screen">
      <h1>Upkeep</h1>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data?.mirror && <p className="problem" role="alert">The copy of the wiki in git is behind. It is tried again after the next change. {data.mirror}</p>}
      {data?.meaning && <p className="problem" role="alert">The search by meaning is behind. It is tried again after the next change. {data.meaning}</p>}
      {data && <>
        <h2>Open comments</h2>
        {data.comments.length ? <ul className="results">{data.comments.map((one) => (
          <li key={one.id}><a href={`${pageUrl(one.path)}#comment-${one.id}`}>{one.title}</a> <span className="quiet">{one.author}, {when(one.created_at)}{one.replies > 0 && `, ${one.replies} ${one.replies === 1 ? "answer" : "answers"}`}</span><p>{one.text}</p></li>
        ))}</ul> : <p className="quiet">No comment waits for an answer.</p>}
        <h2>Linked, and not written</h2>
        {data.missing.length ? (
          <ul className="results">{data.missing.map(({ target, sources }) => (
            <li key={target}><a className="missing" href={newUrl(target)}>{target}</a> <span className="quiet">wanted by </span>
              {sources.map((path, index) => <span key={path}>{index > 0 && ", "}<a href={pageUrl(path)}>{path}</a></span>)}</li>
          ))}</ul>
        ) : <p className="quiet">Every link finds its document.</p>}
        <h2>Nothing links to these</h2>
        {data.unlinked.length ? <ul className="results">{data.unlinked.map(({ path, title }) => <li key={path}><a href={pageUrl(path)}>{title}</a> <span className="quiet">{path}</span></li>)}</ul>
          : <p className="quiet">Every document has a link to it.</p>}
      </>}
    </main>
  );
}

interface Access {
  principals: { id: number; name: string; kind: "person" | "agent"; role: string; email: string | null; publish_under: string[]; created_at: string; revoked_at: string | null; last_call: string | null }[];
  closed: { id: number; folder: string; readers: number[] }[];
  calls: { id: number; name: string; tool: string; input: string; failed: boolean; created_at: string }[];
}

const ROLE_WORDS: Record<string, string> = { reader: "reads", proposer: "reads and proposes", editor: "reads, publishes and reviews", owner: "does everything" };

export function AccessScreen({ provider }: { provider: boolean }) {
  const { data, error, reload } = useApi<Access>("/access");
  const [kind, setKind] = useState<"agent" | "person">("agent");
  const [name, setName] = useState("");
  const [role, setRole] = useState("proposer");
  const [folders, setFolders] = useState("");
  const [email, setEmail] = useState("");
  const [made, setMade] = useState<{ name: string; token: string; kind: string } | null>(null);
  const { busy, error: failure, run } = useAction();
  useTitle("Access");
  const roles = kind === "agent" ? ["reader", "proposer"] : ["reader", "proposer", "editor"];
  const create = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const result = await post<{ token: string }>("/access", {
        name, kind, role, publish_under: role === "proposer" ? folders.split(",").map((one) => one.trim()).filter(Boolean) : [],
        ...(kind === "person" && email.trim() ? { email } : {}),
      });
      setMade({ name, token: result.token, kind });
      setName("");
      setEmail("");
      reload();
    });
  };
  return (
    <main className="screen wide-screen">
      <h1>Access</h1>
      {made && (
        <div className="panel" role="status">
          <p>Copy this now. The wiki keeps only a fingerprint of it, and cannot show it again.</p>
          <pre className="source">{made.kind === "agent"
            ? `claude mcp add --transport http lonely-wiki ${location.origin}/mcp --header "Authorization: Bearer ${made.token}"`
            : `${location.origin}/sign-in#${made.token}`}</pre>
          <p className="quiet">{made.kind === "agent" ? `It connects Claude Code as ${made.name}. Another client needs the address and the header.` : `Send it to ${made.name}. Whoever opens it signs in as ${made.name}.`}</p>
          <button onClick={() => setMade(null)}>I copied it</button>
        </div>
      )}
      <form className="panel stack" onSubmit={create}>
        <h2>Give access</h2>
        <div className="row">
          <label>To<select value={kind} onChange={(event) => { setKind(event.target.value as "agent"); setRole("proposer"); }}><option value="agent">An agent</option><option value="person">A person</option></select></label>
          <label>Name<input required maxLength={80} value={name} onChange={(event) => setName(event.target.value)} placeholder={kind === "agent" ? "claude-code" : "Name of the person"} /></label>
          <label>Role<select value={role} onChange={(event) => setRole(event.target.value)}>{roles.map((one) => <option key={one} value={one}>{one}: {ROLE_WORDS[one]}</option>)}</select></label>
        </div>
        {role === "proposer" && <label>Folders where it publishes without a review<input value={folders} onChange={(event) => setFolders(event.target.value)} placeholder="None. For example: drafts, meetings" spellCheck={false} /></label>}
        {provider && kind === "person" && <label>Email at the identity provider<input type="email" value={email} onChange={(event) => setEmail(event.target.value)} placeholder="Leave empty for an access token only" /></label>}
        <div className="actions"><button className="primary" disabled={busy}>Create the access</button></div>
        {failure && <p className="problem" role="alert">{failure}</p>}
      </form>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data && <>
        <div className="scroll-x"><table className="list">
          <thead><tr><th>Name</th><th>May</th><th>Publishes alone in</th>{provider && <th>Signs in as</th>}<th>Last call of a tool</th><th><span className="hidden">Revoke</span></th></tr></thead>
          <tbody>{data.principals.map((one) => (
            <tr key={one.id} className={one.revoked_at ? "quiet" : ""}>
              <td>{one.name}{one.kind === "agent" && <span className="quiet"> (agent)</span>}</td>
              <td>{one.revoked_at ? `revoked ${when(one.revoked_at)}` : ROLE_WORDS[one.role]}</td>
              <td>{one.role === "editor" || one.role === "owner" ? "everywhere" : one.publish_under.join(", ") || "nowhere"}</td>
              {provider && <td>{one.kind === "person" && !one.revoked_at && <EmailOf key={one.email} id={one.id} name={one.name} email={one.email ?? ""} onChanged={reload} />}</td>}
              <td className="date">{one.last_call ? when(one.last_call) : "never"}</td>
              <td>{!one.revoked_at && one.role !== "owner" && <button disabled={busy} onClick={() => void run(async () => { await remove(`/access/${one.id}`); reload(); })}>Revoke</button>}</td>
            </tr>
          ))}</tbody>
        </table></div>
        <ClosedFolders access={data} onChanged={reload} />
        <h2>What the agents did</h2>
        {data.calls.length ? <div className="scroll-x"><table className="list">
          <thead><tr><th>When</th><th>Agent</th><th>Tool</th><th>Asked</th></tr></thead>
          <tbody>{data.calls.map((call) => (
            <tr key={call.id}><td className="date">{when(call.created_at)}</td><td>{call.name}</td><td>{call.tool}{call.failed && <span className="problem"> refused</span>}</td><td><code className="clip">{call.input}</code></td></tr>
          ))}</tbody>
        </table></div> : <p className="quiet">No agent called a tool yet. The last 100 calls appear here.</p>}
      </>}
    </main>
  );
}

function EmailOf({ id, name, email, onChanged }: { id: number; name: string; email: string; onChanged: () => void }) {
  const [value, setValue] = useState<string | null>(null);
  const { busy, error, run } = useAction();
  if (value === null) return <>{email} <button onClick={() => setValue(email)}>{email ? "Change" : "Give an email"}</button></>;
  return (
    <form className="actions" onSubmit={(event) => { event.preventDefault(); void run(async () => { await post(`/access/${id}/email`, { email: value }); setValue(null); onChanged(); }); }}>
      <input type="email" aria-label={`Email of ${name}`} value={value} autoFocus onChange={(event) => setValue(event.target.value)} />
      <button disabled={busy}>Save</button><button type="button" className="quiet-button" onClick={() => setValue(null)}>Cancel</button>
      {error && <p className="problem" role="alert">{error}</p>}
    </form>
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
    <section aria-label="Closed folders">
      <h2>Closed folders</h2>
      <p>Everyone with access reads every folder, except the ones closed here. The owner reads all of them.</p>
      {access.closed.length > 0 && <div className="scroll-x"><table className="list">
        <thead><tr><th>Folder</th><th>Who reads it</th><th><span className="hidden">Actions</span></th></tr></thead>
        <tbody>{access.closed.map((one) => (
          <tr key={one.id}><td><code>{one.folder}</code></td><td>{["the owner", names(one.readers)].filter(Boolean).join(", ")}</td>
            <td><div className="actions">
              <button disabled={busy} onClick={() => { setFolder(one.folder); setReaders(one.readers); }}>Change</button>
              <button disabled={busy} onClick={() => void run(async () => { await remove(`/closed/${one.id}`); onChanged(); })}>Open to everyone</button>
            </div></td></tr>
        ))}</tbody>
      </table></div>}
      <form className="panel stack" onSubmit={save}>
        <label>Folder to close<input required value={folder} onChange={(event) => setFolder(event.target.value)} placeholder="people/salaries" spellCheck={false} /></label>
        {others.length > 0 && <fieldset><legend>Who reads it, besides the owner</legend>
          {others.map((one) => (
            <label className="choice" key={one.id}><input type="checkbox" checked={readers.includes(one.id)}
              onChange={(event) => setReaders(event.target.checked ? [...readers, one.id] : readers.filter((id) => id !== one.id))} /> {one.name}{one.kind === "agent" && <span className="quiet">(agent)</span>}</label>
          ))}
        </fieldset>}
        <div className="actions"><button disabled={busy}>{editing ? "Save who reads it" : "Close the folder"}</button></div>
        {error && <p className="problem" role="alert">{error}</p>}
      </form>
    </section>
  );
}

export function SignIn({ onSignedIn }: { onSignedIn: (me: Me) => void }) {
  const [token, setToken] = useState("");
  const { busy, error, run } = useAction();
  useTitle("Sign in");
  const enter = (value: string) => run(async () => {
    await post("/session", { token: value });
    onSignedIn(await get<Me>("/me"));
  });
  // The token is after `#`, which a browser never sends, so it stays out of every log.
  const { data: ways } = useApi<{ provider: boolean; refused: string }>("/sign-in");
  const [given] = useState(() => (location.pathname === "/sign-in" ? location.hash.slice(1) : ""));
  return (
    <main className="sign-in">
      <h1>lonely-wiki</h1>
      {ways?.refused && <p className="problem" role="alert">{ways.refused}</p>}
      {ways?.provider && !given && <>
        <p><a className="button primary" href="/api/oidc/start">Sign in with your account</a></p>
        <p className="quiet">Or with an access token:</p>
      </>}
      <form className="stack" onSubmit={(event) => { event.preventDefault(); void enter(given || token); }}>
        {given ? <p>Your address holds an access token.</p> : (
          <label>Access token<input type="password" required autoComplete="current-password" value={token} onChange={(event) => setToken(event.target.value)} /></label>
        )}
        <div className="actions"><button className={ways?.provider && !given ? "" : "primary"} disabled={busy}>Sign in</button></div>
        {error && <p className="problem" role="alert">{error}</p>}
      </form>
      {!given && <p className="quiet">The wiki printed an address to sign in when it started. <code>pnpm start --sign-in</code> prints a new one.</p>}
    </main>
  );
}
