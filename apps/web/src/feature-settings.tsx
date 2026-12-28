import { type FormEvent, useEffect, useState } from "react";

import { get, post, type Me } from "./api.ts";
import { Picker } from "./controls.tsx";
import { useAction, useApi, useTitle } from "./hooks.ts";
import { Icon, type IconName } from "./icons.tsx";
import { setUnsaved } from "./router.tsx";
import { Field, Form } from "./validation.tsx";
import { t } from "./words.ts";

type Flag = "anonymous" | "mcp" | "chat";
type Model = { provider: string; model: string; max_tokens: number; timeout: number; temperature: number };
type Provider = { id: string; model: string; available: boolean; credential: "none" | "stored" | "locked" | "environment" };
type Settings = Record<Flag, boolean | null> & {
  revision: string;
  ai: Model | null;
  defaults: Record<Flag, boolean>;
  can_store: boolean;
  providers: Provider[];
};
const path = "/admin/features";
const names: Record<string, string> = { ollama: "Ollama", openai: "OpenAI", claude: "Claude", gemini: "Gemini" };

export function FeatureSettings({ onMe }: { onMe: (me: Me) => void }) {
  const { data, error } = useApi<Settings>(path);
  useTitle(t("Features and AI"));
  return <main className="screen administration-overview feature-settings">
    <p className="administration-kicker">{t("Administration")}</p>
    <h1>{t("Features and AI")}</h1>
    <p className="quiet">{t("Changes apply to this wiki as soon as you save. Choose the installation default to follow the server configuration.")}</p>
    {error && <p className="problem" role="alert">{error.message}</p>}
    {!data && !error && <p role="status">{t("Loading the settings…")}</p>}
    {data && <FeatureForm first={data} onMe={onMe} />}
  </main>;
}

function FeatureForm({ first, onMe }: { first: Settings; onMe: (me: Me) => void }) {
  const [kept, setKept] = useState(first);
  const [draft, setDraft] = useState(first);
  const [secret, setSecret] = useState("");
  const [remove, setRemove] = useState(false);
  const [saved, setSaved] = useState(false);
  const { busy, error, run, clear } = useAction();
  const { ai, providers, defaults } = draft;
  const selected = providers.find((p) => p.id === ai?.provider);
  const cloud = selected && selected.id !== "ollama";
  const dirty = !!secret || remove || JSON.stringify(draft) !== JSON.stringify(kept);
  useEffect(() => { setUnsaved(dirty); return () => setUnsaved(false); }, [dirty]);
  useEffect(clear, [clear, draft, secret, remove]);
  const enabled = (flag: Flag) => draft[flag] ?? defaults[flag];
  const setModel = (change: Partial<Model>) => { if (ai) setDraft({ ...draft, ai: { ...ai, ...change } }); };
  const choose = (id: string) => {
    const provider = providers.find((p) => p.id === id);
    setSecret(""); setRemove(false);
    setDraft({ ...draft, ai: provider ? (kept.ai?.provider === id ? kept.ai : {
      provider: id, model: provider.model, max_tokens: 4096, timeout: 150, temperature: 20,
    }) : null });
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    setSaved(false);
    void run(async () => {
      const next = await post<Settings>(path, {
        revision: draft.revision, anonymous: draft.anonymous, mcp: draft.mcp, chat: draft.chat, ai,
        ...(cloud && (secret || remove) ? { credential: { provider: selected.id, value: remove ? null : secret.trim() } } : {}),
      });
      setKept(next); setDraft(next); setSecret(""); setRemove(false); setSaved(true);
      onMe(await get<Me>("/me"));
    });
  };
  const feature = (flag: Flag, icon: IconName, label: string, text: string) => (
    <div className="feature-row">
      <span className="administration-card-icon"><Icon name={icon} size={20} /></span>
      <div><strong>{label}</strong><p>{text}</p></div>
      <Picker label={label} value={draft[flag] === null ? "" : String(draft[flag])} disabled={busy}
        options={[
          { value: "", label: defaults[flag] ? t("Default · On") : t("Default · Off") },
          { value: "true", label: t("On"), icon: "check" },
          { value: "false", label: t("Off") },
        ]} onChange={(value) => setDraft({ ...draft, [flag]: value === "" ? null : value === "true" })} />
    </div>
  );
  const number = (key: "max_tokens" | "timeout" | "temperature", label: string, values: number[], factor = 1) => ai && (
    <Picker label={label} value={String(ai[key])} disabled={busy}
      options={[...new Set([...values, ai[key]])].sort((a,b) => a-b).map((n) => ({ value: String(n), label: String(n / factor) }))}
      onChange={(value) => setModel({ [key]: Number(value) })} />
  );
  const needKey = cloud && enabled("chat") && (selected.credential === "none" || selected.credential === "locked");
  return <Form onSubmit={submit}>
    <section className="feature-flags" aria-label={t("Features and AI")}>
      {feature("anonymous", "eye", t("Anonymous reading"), t("Anyone with the address can read published pages, the feed and the sitemap. Closed folders stay private."))}
      {feature("mcp", "access", "MCP", t("External agents use /mcp with their own tokens and permissions."))}
      {feature("chat", "assistant", t("AI assistant"), t("Allow signed-in authors to ask questions and prepare drafts for review."))}
    </section>
    <section className="panel stack feature-model">
      <h2>{t("Chat model")}</h2>
      <div className="feature-fields">
        <Picker label={t("Provider")} value={ai?.provider ?? ""} disabled={busy} onChange={choose}
          options={[{ value: "", label: t("Installation default") }, ...providers.map((p) => ({ value: p.id, label: names[p.id] ?? p.id }))]} />
        {ai && <Field label={t("Model")} value={ai.model} required maxLength={160} disabled={busy} spellCheck={false}
          autoComplete="off" onChange={(event) => setModel({ model: event.target.value })} />}
      </div>
      {!ai && <p className="quiet">{providers.some((p) => p.available)
        ? providers.filter((p) => p.available).map((p) => names[p.id] + " · " + p.model).join(", ")
        : t("Choose a provider to configure the first model.")}</p>}
      {ai && <>
        <p className="quiet">{cloud
          ? t("This provider receives the prompt and relevant wiki content. Usage charges may apply.")
          : t("Use the name of a model installed on the wiki’s Ollama server.")}</p>
        <div className="feature-fields">
          {number("max_tokens", t("Output token limit"), [256, 512, 1024, 2048, 4096, 8192])}
          {number("timeout", t("Timeout in seconds"), [5, 15, 30, 60, 90, 120, 150, 180, 240, 300])}
          {!cloud && number("temperature", t("Temperature"), [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100], 100)}
        </div>
      </>}
      {cloud && <div className="feature-key stack">
        <strong>{t("API key")}</strong>
        <p className="quiet">{selected.credential === "stored" ? t("An encrypted key is saved. Leave this field empty to keep it.")
          : selected.credential === "environment" ? t("The installation provides this key. A saved key takes priority for this model.")
          : selected.credential === "locked" ? t("The saved key cannot be opened. Restore the master key or replace this credential.")
          : t("This provider needs an API key.")}</p>
        {draft.can_store ? <Field label={t("New API key")} type="password" value={secret} autoComplete="new-password"
          required={!!needKey && !remove} disabled={busy || remove} maxLength={4096} onChange={(event) => setSecret(event.target.value)} />
          : <p className="notice">{t("Set WIKI_AI_MASTER_KEY on the server to save encrypted keys.")}</p>}
        {(selected.credential === "stored" || selected.credential === "locked") && <label className="choice">
          <input type="checkbox" checked={remove} disabled={busy} onChange={(event) => { setRemove(event.target.checked); setSecret(""); }} />
          {t("Remove the stored key when saving")}
        </label>}
      </div>}
    </section>
    {enabled("anonymous") && !(kept.anonymous ?? defaults.anonymous) && <p className="notice" role="status">{t("Saving will open this wiki to visitors without signing in.")}</p>}
    {error && <p className="problem" role="alert">{error}</p>}
    <div className="actions feature-save">
      <button type="submit" className="primary" disabled={busy || !dirty}>{t("Save changes")}</button>
      <button type="button" disabled={busy || !dirty} onClick={() => { setDraft(kept); setSecret(""); setRemove(false); setSaved(false); }}>{t("Cancel")}</button>
      {saved && !dirty && <span role="status">{t("Settings saved.")}</span>}
    </div>
  </Form>;
}
