// What the owner makes of the wiki: its name, its logo, and the menu that the sidebar shows
// before the documents. Everything is saved at once, and the server checks every value again.
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { ComboBox, Input, Label, ListBox, ListBoxItem, Popover } from "react-aria-components";

import { type DocumentEntry, type Me, type WikiSettings, get, post } from "./api.ts";
import { Brand } from "./brand.tsx";
import { Picker } from "./controls.tsx";
import { documentsFor } from "./document-search.ts";
import { PRODUCT, useAction, useApi, useTitle } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { setUnsaved } from "./router.tsx";
import { Field, Form, useIssue } from "./validation.tsx";
import { rich, t } from "./words.ts";

export function SettingsScreen({ documents, onMe }: { documents: readonly DocumentEntry[]; onMe: (me: Me) => void }) {
  const { data, error } = useApi<WikiSettings>("/settings");
  useTitle(t("Settings"));
  return (
    <main className="screen">
      <h1>{t("Settings")}</h1>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {!data && !error && <p className="quiet">{t("Loading the settings…")}</p>}
      {data && <SettingsForm first={data} documents={documents} onMe={onMe} />}
    </main>
  );
}

/** A link of the menu while it is edited. The key follows it when it moves, and the focus with it. */
interface Row { key: number; label: string; to: string; missing: boolean }

function SettingsForm({ first, documents, onMe }: { first: WikiSettings; documents: readonly DocumentEntry[]; onMe: (me: Me) => void }) {
  const keys = useRef(0);
  const rowsOf = (settings: WikiSettings): Row[] => settings.menu.map((link) => ({ key: ++keys.current, ...link }));
  const [kept, setKept] = useState(first);
  const [name, setName] = useState(first.name);
  const [logo, setLogo] = useState(first.logo?.path ?? "");
  const [rows, setRows] = useState<Row[]>(() => rowsOf(first));
  const [saved, setSaved] = useState(false);
  /** What a screen reader is told after a link moves or leaves. */
  const [said, setSaid] = useState("");
  /** The button or the field that takes the focus after the list changes. */
  const [focus, setFocus] = useState<{ key: number; on: "up" | "down" | "label" } | "add" | null>(null);
  const list = useRef<HTMLOListElement>(null);
  const add = useRef<HTMLButtonElement>(null);
  const { busy, error, run, clear } = useAction();
  const { limits } = kept;
  // What refused the last attempt may be what the owner just corrected.
  useEffect(clear, [clear, name, logo, rows]);

  const changed = name !== kept.name || logo !== (kept.logo?.path ?? "")
    || JSON.stringify(rows.map(({ label, to }) => [label, to])) !== JSON.stringify(kept.menu.map(({ label, to }) => [label, to]));
  useEffect(() => setUnsaved(changed), [changed]);
  useEffect(() => () => setUnsaved(false), []);
  // A button that moved a link stays under the finger. At an end of the list, the other one takes over.
  useEffect(() => {
    if (focus === "add") add.current?.focus();
    else if (focus) {
      const row = list.current?.querySelector(`[data-key="${focus.key}"]`);
      (row?.querySelector<HTMLElement>(`[data-focus="${focus.on}"]:not(:disabled)`) ?? row?.querySelector<HTMLElement>("button[data-focus]:not(:disabled)"))?.focus();
    }
  }, [focus]);

  const edit = (key: number, change: Partial<Row>) => setRows(rows.map((row) => (row.key === key ? { ...row, ...change } : row)));
  const move = (index: number, by: -1 | 1) => {
    const next = [...rows];
    const [row] = next.splice(index, 1);
    if (!row) return;
    next.splice(index + by, 0, row);
    setRows(next);
    setFocus({ key: row.key, on: by < 0 ? "up" : "down" });
    setSaid(t("Link {from} is now link {to} of {count}.", { from: index + 1, to: index + by + 1, count: rows.length }));
  };
  const take = (index: number) => {
    setRows(rows.filter((_, at) => at !== index));
    setFocus("add");
    setSaid(t("Link {number} was removed.", { number: index + 1 }));
  };
  const append = () => {
    const key = ++keys.current;
    setRows([...rows, { key, label: "", to: "", missing: false }]);
    setFocus({ key, on: "label" });
  };

  const save = (event: FormEvent) => {
    event.preventDefault();
    setSaved(false);
    void run(async () => {
      await post("/settings", { name, logo: logo || null, menu: rows.map(({ label, to }) => ({ label, to })) });
      const [fresh, me] = await Promise.all([get<WikiSettings>("/settings"), get<Me>("/me")]);
      setKept(fresh);
      setName(fresh.name);
      setLogo(fresh.logo?.path ?? "");
      setRows(rowsOf(fresh));
      setSaved(true);
      onMe(me);
    });
  };

  const stays = logo !== "" && logo === kept.logo?.path ? kept.logo.problem : null;
  const image = kept.images.find((one) => one.path === logo);
  const revision = image && !image.closed ? documents.find((one) => one.path === logo)?.current_revision_id : undefined;
  const access = (words: ReactNode) => <a href="/access">{words}</a>;
  return (
    <Form className="stack" onSubmit={save}>
      <section className="panel stack" aria-labelledby="settings-name">
        <h2 id="settings-name">{t("Name and logo")}</h2>
        <label>{t("Name of the wiki")}
          <input value={name} maxLength={limits.name} placeholder={PRODUCT} onChange={(event) => setName(event.target.value)} />
        </label>
        <Picker label={t("Logo")} value={logo} onChange={setLogo} options={[
          { value: "", label: t("No logo: the mark of lonely-wiki"), icon: "graph" },
          ...(kept.logo && !kept.images.some((one) => one.path === kept.logo?.path) ?
            [{ value: kept.logo.path, disabled: true, label: t("{path} (deleted)", { path: kept.logo.path }) }] : []),
          ...kept.images.map((one) => ({ value: one.path, disabled: one.closed, icon: "image" as const,
            label: one.closed ? t("{path} (in a closed folder)", { path: one.path }) : one.path })),
        ]} />
        {stays === "closed" && <p className="problem" role="alert">{rich("{path} is in a closed folder now, so the wiki shows no logo. Choose another image, or open the folder in <link>Access</link>.", { path: <code>{logo}</code>, link: access })}</p>}
        {stays === "gone" && <p className="problem" role="alert">{rich("{path} was deleted, so the wiki shows no logo. Choose another image, or none.", { path: <code>{logo}</code> })}</p>}
        {kept.images.length === 0 && <p className="quiet">{rich("The wiki holds no image yet. <link>Add one</link>, then choose it here.", { link: (words) => <a href="/new?path=logo.png">{words}</a> })}</p>}
        <p className="brand-preview"><span className="quiet">{t("In the sidebar:")}</span> <span className="brand"><Brand name={name.trim()} logo={revision ? `/raw/${revision}` : null} /></span></p>
        <p className="quiet">{t("The sign-in page shows the name and the logo to anyone who opens the address of the wiki, before they sign in. So both are public, even when the wiki is not, and an image in a closed folder cannot be the logo.")}</p>
      </section>

      <section className="panel stack" aria-labelledby="settings-menu">
        <h2 id="settings-menu">{t("Menu")}</h2>
        <p className="quiet">{t("Links that the sidebar shows before the documents. Each one goes to a document of the wiki, or to an outside address that starts with https://, which opens in a new tab. A link to a document in a closed folder is shown only to who reads the folder.")}</p>
        {rows.length === 0 && <p>{t("The menu has no link yet. Add the first one, such as the page where a new person starts.")}</p>}
        <ol className="menu-links" ref={list}>
          {rows.map((row, index) => (
            <li key={row.key} data-key={row.key}>
              <div className="menu-link">
                <Field label={t("Label")} data-focus="label" required maxLength={limits.label} value={row.label} onChange={(event) => edit(row.key, { label: event.target.value })} />
                <Destination documents={documents} value={row.to} onChange={(to) => edit(row.key, { to, missing: false })} />
                <div className="actions">
                  <button type="button" className="icon-button" data-focus="up" disabled={index === 0} aria-label={t("Move link {number} up", { number: index + 1 })} title={t("Move link {number} up", { number: index + 1 })} onClick={() => move(index, -1)}><Icon name="up" /></button>
                  <button type="button" className="icon-button" data-focus="down" disabled={index === rows.length - 1} aria-label={t("Move link {number} down", { number: index + 1 })} title={t("Move link {number} down", { number: index + 1 })} onClick={() => move(index, 1)}><Icon name="down" /></button>
                  <button type="button" className="icon-button" aria-label={t("Remove link {number}", { number: index + 1 })} title={t("Remove link {number}", { number: index + 1 })} onClick={() => take(index)}><Icon name="trash" /></button>
                </div>
                {row.missing && <p className="problem">{t("The document of this link was deleted, so nobody sees the link. Choose another document, or remove the link.")}</p>}
              </div>
            </li>
          ))}
        </ol>
        <div className="actions">
          <button type="button" ref={add} disabled={rows.length >= limits.links} onClick={append}><Icon name="plus" />{t("Add a link")}</button>
          {rows.length >= limits.links && <span className="quiet">{t("The menu has its {count} links, so that the sidebar stays a sidebar. Remove one to add another.", { count: limits.links })}</span>}
        </div>
        <p className="hidden" role="status">{said}</p>
      </section>

      <div className="actions">
        {/* Not disabled while it saves: a button that is turned off loses the focus, and a second press does nothing anyway. */}
        <button className="primary" aria-disabled={busy || undefined}>{t("Save the settings")}</button>
        {saved && !changed && <span role="status">{t("The settings are saved.")}</span>}
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
    </Form>
  );
}

function Destination({ documents, value, onChange }: { documents: readonly DocumentEntry[]; value: string; onChange: (to: string) => void }) {
  const { input, issue } = useIssue({ value, required: true });
  return (
    <ComboBox className="link-destination" allowsCustomValue isRequired validationBehavior="aria" inputValue={value}
      items={documentsFor(value, documents, 12)} onInputChange={onChange}>
      <Label>{t("Goes to")}</Label>
      <Input {...input} spellCheck={false} autoCapitalize="none" placeholder={t("A document, or https://…")} />
      {issue}
      <Popover className="choices-popover" offset={6}>
        <ListBox<DocumentEntry> className="picker-list">
          {(one) => <ListBoxItem className="picker-item" id={one.path} textValue={one.path}>
            <Icon name="file" /><span>{one.title}<small>{one.path}</small></span>
          </ListBoxItem>}
        </ListBox>
      </Popover>
    </ComboBox>
  );
}
