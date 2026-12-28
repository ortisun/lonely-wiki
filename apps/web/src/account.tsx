import { type FormEvent, useEffect, useState } from "react";

import { type Me, get, post } from "./api.ts";
import { Brand } from "./brand.tsx";
import { PasswordField } from "./controls.tsx";
import { setWikiName, useAction, useApi, useTitle } from "./hooks.ts";
import { roleName } from "./kind-names.ts";
import { CodeStep, SecondFactor } from "./second-factor.tsx";
import { Field, Form } from "./validation.tsx";
import { language, languages, setLanguage, t } from "./words.ts";

/** On the machine of whoever runs it, the address that the wiki prints is enough. */
const here = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);

const givenToken = (): string => (location.pathname === "/sign-in" ? location.hash.slice(1) : "");

export function SignIn({ visitor, onSignedIn }: { visitor: boolean; onSignedIn: (me: Me, next: string) => void }) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [token, setToken] = useState("");
  const [local, setLocal] = useState(false);
  const [byToken, setByToken] = useState(false);
  const { busy, error, run, clear } = useAction();
  useTitle(t("Sign in"));
  // The name and the logo of the wiki come with the ways to sign in: they are public, as this page is.
  const { data: ways, error: silent } = useApi<{ provider: boolean; provider_name?: string; firebase_password?: boolean; mail: boolean; refused: string; name: string; logo: string | null }>("/sign-in");
  useEffect(() => { if (ways) setWikiName(ways.name); }, [ways]);
  const [forgot, setForgot] = useState(false);
  // The token is after `#`, which a browser never sends, so it stays out of every log.
  const [given, setGiven] = useState(givenToken);
  // The password was right and the account has a second factor: the code is still to come.
  const [code, setCode] = useState(false);
  // An address pasted in a tab that already shows this page changes only what is after `#`.
  useEffect(() => {
    const read = () => setGiven(givenToken());
    addEventListener("hashchange", read);
    return () => removeEventListener("hashchange", read);
  }, []);
  const firebase = !given && ways?.provider_name === "Firebase";
  const useFirebase = firebase && !local;
  const useToken = useFirebase ? !ways?.firebase_password : byToken;
  const signedIn = async () => {
    const me = await get<Me>("/me");
    onSignedIn(me, given && !me.has_password && !ways?.provider && !here && (me.email || me.can.manage) ? "/account" : "/");
  };
  const enter = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      if (useFirebase) {
        await post("/session/firebase", useToken ? { id_token: token } : { email, password });
        setPassword("");
        setToken("");
        await signedIn();
        return;
      }
      const answer = await post<{ second_factor?: boolean }>("/session", given || byToken ? { token: given || token } : { email, password });
      if (answer.second_factor) setCode(true);
      else await signedIn();
    });
  };
  // An address that came by email is spent by now, so starting again is with the email and the password.
  const again = () => {
    setCode(false);
    setPassword("");
    if (given) history.replaceState(null, "", "/sign-in");
    setGiven("");
  };
  if (code) return (
    <main className="sign-in">
      <h1><Brand name={ways?.name ?? ""} logo={ways?.logo ?? null} size={26} /></h1>
      <CodeStep onSignedIn={signedIn} onCancel={again} />
      <LanguageSwitch />
    </main>
  );
  return (
    <main className="sign-in">
      <h1>{ways || silent ? <Brand name={ways?.name ?? ""} logo={ways?.logo ?? null} size={26} /> : <span className="brand-name">&nbsp;</span>}</h1>
      {ways?.refused && <p className="problem" role="alert">{ways.refused}</p>}
      {firebase && <p>
        <button type="button" className="quiet-button" disabled={busy} onClick={() => {
          setLocal(!local);
          setByToken(false);
          setPassword("");
          setToken("");
          clear();
        }}>{useFirebase ? t("Use a wiki account") : t("Sign in with {provider}", { provider: "Firebase" })}</button>
      </p>}
      {ways?.provider && !firebase && !given && <>
        <p><a className="button primary" href="/api/oidc/start">{ways.provider_name ? t("Sign in with {provider}", { provider: ways.provider_name }) : t("Sign in with your account")}</a></p>
        <p className="quiet">{t("Or with a password of this wiki:")}</p>
      </>}
      <Form className="stack" onChange={clear} onSubmit={enter}>
        {given ? <p>{t("This address signs you in.")}</p>
          : useToken ? <Field label={useFirebase ? t("Firebase ID token") : t("Access token")} type="password" required autoComplete="off" value={token} onChange={(event) => setToken(event.target.value)} />
          : <>
            <Field label={t("Email")} type="email" required autoComplete="username" value={email} onChange={(event) => setEmail(event.target.value)} />
            <PasswordField title={t("Password")} required autoComplete="current-password" value={password} onChange={(event) => setPassword(event.target.value)} />
          </>}
        <div className="actions">
          <button className={ways?.provider && !given && !firebase ? "" : "primary"} disabled={busy}>{useFirebase ? t("Sign in with {provider}", { provider: "Firebase" }) : t("Sign in")}</button>
          {!useFirebase && !given && <button type="button" className="quiet-button" onClick={() => { setByToken(!byToken); clear(); }}>{byToken ? t("Use a password") : t("Use an access token")}</button>}
        </div>
        {error && <p className="problem" role="alert">{error}</p>}
      </Form>
      {!useFirebase && !given && ways?.mail && (forgot ? <Forgot email={email} onClose={() => setForgot(false)} />
        : <p><button type="button" className="quiet-button" onClick={() => setForgot(true)}>{t("Forgot the password?")}</button></p>)}
      {!useFirebase && !given && <p className="quiet">{ways?.mail ? t("The first time, open the address that the owner of the wiki sent you.") : t("The first time, open the address that the owner of the wiki sent you. If you forgot the password, ask them for a new one.")}</p>}
      {!given && <p className="quiet">{t("If this wiki is yours and new, its log has the address to sign in.")}</p>}
      {visitor && <p><a href="/">{t("Read without signing in")}</a></p>}
      <LanguageSwitch />
    </main>
  );
}

/**
 * An address to sign in, sent to the email of whoever forgot the password. The answer is the
 * same for an email that has access and for one that has none, so nobody learns who is here.
 */
function Forgot({ email: typed, onClose }: { email: string; onClose: () => void }) {
  const [email, setEmail] = useState(typed);
  const [asked, setAsked] = useState(false);
  const { busy, error, run } = useAction();
  const ask = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => { await post("/forgot", { email }); setAsked(true); });
  };
  if (asked) return <p className="panel" role="status">{t("If {email} has access to this wiki, a message is on its way. The address in it signs you in once, within half an hour, and then you choose a new password.", { email })}</p>;
  return (
    <Form className="panel stack" onSubmit={ask}>
      <h2>{t("Forgot the password?")}</h2>
      <Field label={t("Your email in this wiki")} type="email" required autoComplete="username" autoFocus value={email} onChange={(event) => setEmail(event.target.value)} />
      <div className="actions">
        <button className="primary" disabled={busy}>{t("Send me an address to sign in")}</button>
        <button type="button" className="quiet-button" onClick={onClose}>{t("Cancel")}</button>
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
    </Form>
  );
}

/** Who you are here, and the password you sign in with. */
export function AccountScreen({ me, onMe }: { me: Me; onMe: (me: Me) => void }) {
  const [email, setEmail] = useState(me.email ?? "");
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [saved, setSaved] = useState(false);
  const { busy, error, run } = useAction();
  useTitle(t("Your account"));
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
      <h1>{t("Your account")}</h1>
      <p>{t("You are {name}, with the role {role}.", { name: me.name, role: roleName(me.role) })}</p>
      <LanguageSwitch />
      {!owner && !me.email ? <p>{t("To choose a password you need an email here. Ask the owner of the wiki to give one to your access.")}</p> : (
        <Form className="panel stack" onSubmit={save}>
          <h2>{me.has_password ? t("Change the password") : t("Choose a password")}</h2>
          <p className="quiet">{me.has_password ? t("Your sessions in other browsers end.") : t("From then on you sign in with your email and it, and the address you came with stops working.")}</p>
          <Field label={t("Email")} type="email" required autoComplete="username" readOnly={!owner} value={email} onChange={(event) => setEmail(event.target.value)} />
          {me.has_password && <PasswordField title={t("Current password")} required autoComplete="current-password" value={current} onChange={(event) => setCurrent(event.target.value)} />}
          <PasswordField title={t("New password, of 12 characters or more")} required minLength={12} maxLength={200} autoComplete="new-password" value={password} onChange={(event) => setPassword(event.target.value)} />
          <div className="actions"><button className="primary" disabled={busy}>{t("Save the password")}</button></div>
          {error && <p className="problem" role="alert">{error}</p>}
          {saved && <p role="status">{t("The password is saved.")}</p>}
        </Form>
      )}
      {(me.has_password || me.second_factor) && <SecondFactor me={me} onMe={onMe} />}
    </main>
  );
}

/**
 * The language of the screens. Each one carries its own name, so whoever reads only one of them
 * finds it. Choosing another loads the page again in it.
 */
function LanguageSwitch() {
  return (
    <div className="segmented language" role="group" aria-label={t("Language")}>
      <span className="quiet">{t("Language")}</span>
      {languages.map(({ code, name, tag }) => (
        <button key={code} type="button" lang={tag} aria-pressed={language === code}
          // The wiki writes its messages in the same language. Whoever is not signed in is told nothing, and that is fine.
          onClick={() => void post("/account/language", { language: code }).catch(() => undefined).finally(() => setLanguage(code))}>{name}</button>
      ))}
    </div>
  );
}
