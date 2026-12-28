// The second factor of someone who signs in with a password: the step of the code on the
// sign-in page, and its part of "Your account". The rules are in docs/design.md, "The second factor".
import { type FormEvent, useEffect, useRef, useState } from "react";

import { type Me, get, post } from "./api.ts";
import { PasswordField } from "./controls.tsx";
import { useAction } from "./hooks.ts";
import { groups, qrPath } from "./qr.ts";
import { Field, Form } from "./validation.tsx";
import { plural, rich, t } from "./words.ts";

/** A field for a code. A browser offers the code of an app it knows, and never keeps what was typed. */
function CodeField({ label, value, onChange, digits, focus = true }: { label: string; value: string; onChange: (value: string) => void; digits?: boolean; focus?: boolean }) {
  return (
    <Field label={label} className="code-field" required autoFocus={focus} autoComplete="one-time-code" inputMode={digits ? "numeric" : "text"} autoCapitalize="none" autoCorrect="off" spellCheck={false}
        maxLength={40} value={value} onChange={(event) => onChange(event.target.value)} />
  );
}

/**
 * The second step of a sign-in. The password was right, and the browser holds a ticket that
 * opens nothing: only the code turns it into a session.
 */
export function CodeStep({ onSignedIn, onCancel }: { onSignedIn: () => Promise<void>; onCancel: () => void }) {
  const [code, setCode] = useState("");
  const [recovery, setRecovery] = useState(false);
  const { busy, error, run, clear } = useAction();
  const send = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      await post("/session/code", { code });
      await onSignedIn();
    });
  };
  return (
    <Form className="stack" onSubmit={send}>
      <p>{recovery ? t("Type one of the recovery codes that you kept when you turned the second factor on. Each one works once.")
        : t("This account has a second factor. Type the code that your authenticator app shows for this wiki.")}</p>
      <CodeField key={recovery ? "recovery" : "app"} label={recovery ? t("Recovery code") : t("Code of the app")} value={code} onChange={setCode} digits={!recovery} />
      <div className="actions">
        <button className="primary" disabled={busy}>{t("Sign in")}</button>
        <button type="button" className="quiet-button" onClick={() => { setRecovery(!recovery); setCode(""); clear(); }}>{recovery ? t("Use the code of the app") : t("Use a recovery code")}</button>
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
      <p className="quiet">{rich("Without the phone and without the recovery codes, ask the owner of the wiki to reset your password, which turns the second factor off. The owner starts the server once with <code>--sign-in</code>.", { code: (inside) => <code>{inside}</code> })}</p>
      <p><button type="button" className="quiet-button" onClick={onCancel}>{t("Start again")}</button></p>
    </Form>
  );
}

/** Dark on light in both themes, since a camera reads nothing else, with the quiet zone it needs. */
function QrCode({ rows }: { rows: readonly string[] }) {
  const { size, path } = qrPath(rows);
  return (
    <svg className="qr" role="img" aria-label={t("QR code with the key for the authenticator app")} viewBox={`0 0 ${size} ${size}`} shapeRendering="crispEdges">
      <rect width={size} height={size} fill="#fff" /><path d={path} fill="#000" />
    </svg>
  );
}

interface Setup { secret: string; qr: string[] }

/**
 * The second factor in "Your account": turn it on with an authenticator app, make new recovery
 * codes, turn it off. The secret and the recovery codes are shown once, when they are made.
 */
export function SecondFactor({ me, onMe }: { me: Me; onMe: (me: Me) => void }) {
  const [doing, setDoing] = useState<"on" | "codes" | "off" | null>(null);
  const [setup, setSetup] = useState<Setup | null>(null);
  const [made, setMade] = useState<{ codes: string[]; first: boolean } | null>(null);
  const [current, setCurrent] = useState("");
  const [code, setCode] = useState("");
  const { busy, error, run, clear } = useAction();
  // The form that had the focus is gone when the codes arrive, so the focus goes to them.
  const shown = useRef<HTMLElement>(null);
  useEffect(() => { if (made) shown.current?.focus(); }, [made]);
  const close = () => { setDoing(null); setSetup(null); setCurrent(""); setCode(""); clear(); };
  const act = (action: () => Promise<void>) => (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      await action();
      onMe(await get<Me>("/me"));
    });
  };
  const start = act(async () => {
    setSetup(await post<Setup>("/account/second-factor/start", { current }));
    setCurrent("");
  });
  const confirm = act(async () => {
    const { recovery_codes: codes } = await post<{ recovery_codes: string[] }>("/account/second-factor/confirm", { code });
    close();
    setMade({ codes, first: true });
  });
  const renew = act(async () => {
    const { recovery_codes: codes } = await post<{ recovery_codes: string[] }>("/account/second-factor/recovery-codes", { code });
    close();
    setMade({ codes, first: false });
  });
  const turnOff = act(async () => {
    await post("/account/second-factor/off", { code, ...(me.has_password ? { current } : {}) });
    close();
  });
  const failed = error && <p className="problem" role="alert">{error}</p>;
  const cancel = <button type="button" className="quiet-button" onClick={close}>{t("Cancel")}</button>;
  const password = <PasswordField title={t("Current password")} required autoFocus autoComplete="current-password" value={current} onChange={(event) => setCurrent(event.target.value)} />;

  if (made) return (
    <section ref={shown} tabIndex={-1} className="panel stack" aria-label={t("Second factor")} role="status">
      <h2>{t("Second factor")}</h2>
      <p>{made.first ? t("The second factor is on.") : t("These are your new recovery codes. The ones of before stopped working.")}</p>
      <p>{t("Keep these recovery codes where you keep your passwords. Each one signs you in once, in place of the code of the app, when you do not have the phone. The wiki keeps only their fingerprints and cannot show them again.")}</p>
      <pre className="source recovery-codes">{made.codes.join("\n")}</pre>
      <div className="actions"><button onClick={() => setMade(null)}>{t("I kept them")}</button></div>
    </section>
  );
  if (me.second_factor) return (
    <section className="panel stack" aria-label={t("Second factor")}>
      <h2>{t("Second factor")}</h2>
      <p>{t("The second factor is on. After your password, the wiki asks for a code of your authenticator app.")}</p>
      <p className="quiet">{plural(me.recovery_codes, "{count} recovery code is left.", "{count} recovery codes are left.")}</p>
      {doing === null && <div className="actions">
        <button onClick={() => setDoing("codes")}>{t("Make new recovery codes")}</button>
        <button onClick={() => setDoing("off")}>{t("Turn off the second factor")}</button>
      </div>}
      {doing === "codes" && <Form className="stack" onSubmit={renew}>
        <p className="quiet">{t("The recovery codes of before stop working.")}</p>
        <CodeField label={t("Code of the app, or a recovery code")} value={code} onChange={setCode} />
        <div className="actions"><button className="primary" disabled={busy}>{t("Make new recovery codes")}</button>{cancel}</div>
        {failed}
      </Form>}
      {doing === "off" && <Form className="stack" onSubmit={turnOff}>
        <p className="quiet">{t("From then on your password alone signs you in.")}</p>
        {me.has_password && password}
        <CodeField label={t("Code of the app, or a recovery code")} value={code} onChange={setCode} focus={!me.has_password} />
        <div className="actions"><button className="danger" disabled={busy}>{t("Turn off the second factor")}</button>{cancel}</div>
        {failed}
      </Form>}
    </section>
  );
  return (
    <section className="panel stack" aria-label={t("Second factor")}>
      <h2>{t("Second factor")}</h2>
      <p className="quiet">{t("After your password, the wiki asks for a code that an authenticator app on your phone shows, such as Aegis, Google Authenticator or Microsoft Authenticator. Whoever learns your password does not get in without the phone.")}</p>
      {doing === null && <div className="actions"><button onClick={() => setDoing("on")}>{t("Turn on the second factor")}</button></div>}
      {doing === "on" && !setup && <Form className="stack" onSubmit={start}>
        {password}
        <div className="actions"><button className="primary" disabled={busy}>{t("Show the QR code")}</button>{cancel}</div>
        {failed}
      </Form>}
      {setup && <Form className="stack" onSubmit={confirm}>
        <p>{t("Scan this QR code with the authenticator app on your phone.")}</p>
        <QrCode rows={setup.qr} />
        {/* The groups are apart by a margin and not by spaces, so the key is copied whole. */}
        <p>{t("If the app cannot scan it, type or paste this key in the app:")} <code className="secret-key">{groups(setup.secret).map((group, index) => <span key={index}>{group}</span>)}</code></p>
        <CodeField label={t("Code that the app shows now")} value={code} onChange={setCode} digits />
        <div className="actions"><button className="primary" disabled={busy}>{t("Turn it on")}</button>{cancel}</div>
        {failed}
        <p className="quiet">{t("Nothing changes until the code is right.")}</p>
      </Form>}
    </section>
  );
}
