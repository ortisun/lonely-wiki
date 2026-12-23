import { type FormEvent, useState } from "react";

import { type Me, get, post } from "./api.ts";
import { useAction, useApi, useTitle } from "./hooks.ts";
import { Mark } from "./icons.tsx";

/** On the machine of whoever runs it, the address that the wiki prints is enough. */
const here = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);

export function SignIn({ visitor, onSignedIn }: { visitor: boolean; onSignedIn: (me: Me, next: string) => void }) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [token, setToken] = useState("");
  const [byToken, setByToken] = useState(false);
  const { busy, error, run, clear } = useAction();
  useTitle("Sign in");
  const { data: ways } = useApi<{ provider: boolean; refused: string }>("/sign-in");
  // The token is after `#`, which a browser never sends, so it stays out of every log.
  const [given] = useState(() => (location.pathname === "/sign-in" ? location.hash.slice(1) : ""));
  const enter = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      await post("/session", given || byToken ? { token: given || token } : { email, password });
      const me = await get<Me>("/me");
      onSignedIn(me, given && !me.has_password && !ways?.provider && !here && (me.email || me.can.manage) ? "/account" : "/");
    });
  };
  return (
    <main className="sign-in">
      <h1><Mark size={26} />lonely-wiki</h1>
      {ways?.refused && <p className="problem" role="alert">{ways.refused}</p>}
      {ways?.provider && !given && <>
        <p><a className="button primary" href="/api/oidc/start">Sign in with your account</a></p>
        <p className="quiet">Or with a password of this wiki:</p>
      </>}
      <form className="stack" onSubmit={enter}>
        {given ? <p>This address signs you in.</p>
          : byToken ? <label>Access token<input type="password" required autoComplete="off" value={token} onChange={(event) => setToken(event.target.value)} /></label>
          : <>
            <label>Email<input type="email" required autoComplete="username" value={email} onChange={(event) => setEmail(event.target.value)} /></label>
            <label>Password<input type="password" required autoComplete="current-password" value={password} onChange={(event) => setPassword(event.target.value)} /></label>
          </>}
        <div className="actions">
          <button className={ways?.provider && !given ? "" : "primary"} disabled={busy}>Sign in</button>
          {!given && <button type="button" className="quiet-button" onClick={() => { setByToken(!byToken); clear(); }}>{byToken ? "Use a password" : "Use an access token"}</button>}
        </div>
        {error && <p className="problem" role="alert">{error}</p>}
      </form>
      {!given && <p className="quiet">The first time, open the address that the owner of the wiki sent you. If you forgot the password, ask them for a new one.</p>}
      {!given && <p className="quiet">If this wiki is yours and new, its log has the address to sign in.</p>}
      {visitor && <p><a href="/">Read without signing in</a></p>}
    </main>
  );
}

/** Who you are here, and the password you sign in with. */
export function AccountScreen({ me, onMe }: { me: Me; onMe: (me: Me) => void }) {
  const [email, setEmail] = useState(me.email ?? "");
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [saved, setSaved] = useState(false);
  const { busy, error, run } = useAction();
  useTitle("Your account");
  const owner = me.can.manage;
  const save = (event: FormEvent) => {
    event.preventDefault();
    setSaved(false);
    void run(async () => {
      await post("/account", { password, ...(owner ? { email } : {}), ...(me.has_password ? { current } : {}) });
      onMe(await get<Me>("/me"));
      setCurrent("");
      setPassword("");
      setSaved(true);
    });
  };
  return (
    <main className="screen">
      <h1>Your account</h1>
      <p>You are {me.name}, with the role {me.role}.</p>
      {!owner && !me.email ? <p>To choose a password you need an email here. Ask the owner of the wiki to give one to your access.</p> : (
        <form className="panel stack" onSubmit={save}>
          <h2>{me.has_password ? "Change the password" : "Choose a password"}</h2>
          <p className="quiet">{me.has_password ? "Your sessions in other browsers end." : "From then on you sign in with your email and it, and the address you came with stops working."}</p>
          <label>Email<input type="email" required autoComplete="username" readOnly={!owner} value={email} onChange={(event) => setEmail(event.target.value)} /></label>
          {me.has_password && <label>Current password<input type="password" required autoComplete="current-password" value={current} onChange={(event) => setCurrent(event.target.value)} /></label>}
          <label>New password, of 12 characters or more<input type="password" required minLength={12} maxLength={200} autoComplete="new-password" value={password} onChange={(event) => setPassword(event.target.value)} /></label>
          <div className="actions"><button className="primary" disabled={busy}>Save the password</button></div>
          {error && <p className="problem" role="alert">{error}</p>}
          {saved && <p role="status">The password is saved.</p>}
        </form>
      )}
    </main>
  );
}
