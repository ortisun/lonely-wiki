import { type FormEvent, useState } from "react";

import { post, remove } from "./api.ts";
import { useAction } from "./hooks.ts";
import { Field, Form } from "./validation.tsx";
import { rich, t } from "./words.ts";

/** Someone with access, as the rules name them. */
export interface Named { id: number; name: string; kind: "person" | "agent"; role: string; revoked_at: string | null }
export interface Group { id: number; name: string; members: number[] }
/** A folder or a page that only some read (`read`) or that only some change (`write`). */
export interface Rule { id: number; path: string; page: boolean; mode: "read" | "write"; readers: number[]; groups: number[] }

/** Check boxes for some of the people, agents or groups. */
function Among<T extends { id: number; name: string }>({ legend, all, chosen, onChange, mark }: {
  legend: string; all: readonly T[]; chosen: readonly number[]; onChange: (ids: number[]) => void; mark?: (one: T) => string;
}) {
  if (!all.length) return null;
  return (
    <fieldset><legend>{legend}</legend>
      {all.map((one) => (
        <label className="choice" key={one.id}><input type="checkbox" checked={chosen.includes(one.id)}
          onChange={(event) => onChange(event.target.checked ? [...chosen, one.id] : chosen.filter((id) => id !== one.id))} /> {one.name}{mark?.(one) && <span className="quiet">{mark(one)}</span>}</label>
      ))}
    </fieldset>
  );
}

const agentWord = (one: Named): string => (one.kind === "agent" ? t("(agent)") : "");

/** The groups: sets of people and agents that a rule names as it names one of them. */
export function Groups({ people, groups, onChanged }: { people: readonly Named[]; groups: readonly Group[]; onChanged: () => void }) {
  const [editing, setEditing] = useState<number | null>(null);
  const [name, setName] = useState("");
  const [members, setMembers] = useState<number[]>([]);
  const [removing, setRemoving] = useState<number | null>(null);
  const { busy, error, run } = useAction();
  // The owner reads and changes everything, so a group gives the owner nothing.
  const active = people.filter((one) => !one.revoked_at && one.role !== "owner");
  const names = (ids: readonly number[]) => active.filter((one) => ids.includes(one.id)).map((one) => one.name).join(", ");
  const clear = () => { setEditing(null); setName(""); setMembers([]); };
  const save = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => { await post(editing === null ? "/groups" : `/groups/${editing}`, { name, members }); clear(); onChanged(); });
  };
  return (
    <section aria-label={t("Groups")}>
      <h2>{t("Groups")}</h2>
      <p>{t("A group is a set of people and agents. A rule names a group as it names a person, so whoever joins the group reads or changes what the group does, and whoever leaves it stops.")}</p>
      {groups.length > 0 && <div className="scroll-x"><table className="list">
        <thead><tr><th>{t("Group")}</th><th>{t("Members")}</th><th><span className="hidden">{t("Actions")}</span></th></tr></thead>
        <tbody>{groups.map((one) => (
          <tr key={one.id}><td>{one.name}</td><td>{names(one.members) || <span className="quiet">{t("Nobody yet")}</span>}</td>
            <td>{removing === one.id ? (
              <div className="actions">
                <span>{t("The rules that name it stay, without it.")}</span>
                <button disabled={busy} autoFocus onClick={() => void run(async () => { await remove(`/groups/${one.id}`); setRemoving(null); if (editing === one.id) clear(); onChanged(); })}>{t("Remove the group {name}", { name: one.name })}</button>
                <button className="quiet-button" onClick={() => setRemoving(null)}>{t("Cancel")}</button>
              </div>
            ) : (
              <div className="actions">
                <button disabled={busy} onClick={() => { setEditing(one.id); setName(one.name); setMembers(one.members); }}>{t("Change|verb")}</button>
                <button disabled={busy} onClick={() => setRemoving(one.id)}>{t("Remove")}</button>
              </div>
            )}</td></tr>
        ))}</tbody>
      </table></div>}
      <Form className="panel stack" onSubmit={save}>
        <Field label={editing === null ? t("Name of a new group") : t("Name of the group")} required maxLength={80} value={name} onChange={(event) => setName(event.target.value)} />
        <Among legend={t("Who is in it")} all={active} chosen={members} onChange={setMembers} mark={agentWord} />
        <div className="actions">
          <button disabled={busy}>{editing === null ? t("Create the group") : t("Save the group")}</button>
          {editing !== null && <button type="button" className="quiet-button" onClick={clear}>{t("Cancel")}</button>}
        </div>
        {error && <p className="problem" role="alert">{error}</p>}
      </Form>
    </section>
  );
}

/** Everyone reads every folder and whoever publishes does it anywhere, except where a rule says otherwise. */
export function Rules({ people, groups, rules, onChanged }: { people: readonly Named[]; groups: readonly Group[]; rules: readonly Rule[]; onChanged: () => void }) {
  const [path, setPath] = useState("");
  const [mode, setMode] = useState<Rule["mode"]>("read");
  const [readers, setReaders] = useState<number[]>([]);
  const [chosen, setChosen] = useState<number[]>([]);
  const { busy, error, run } = useAction();
  const others = people.filter((one) => !one.revoked_at && one.role !== "owner");
  const who = (rule: Rule) => [t("the owner"), ...others.filter((one) => rule.readers.includes(one.id)).map((one) => one.name),
    ...groups.filter((one) => rule.groups.includes(one.id)).map((one) => t("the group {name}", { name: one.name }))].join(", ");
  const editing = rules.some((one) => one.path === path);
  const clear = () => { setPath(""); setMode("read"); setReaders([]); setChosen([]); };
  const save = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => { await post("/closed", { folder: path, readers, groups: chosen, mode }); clear(); onChanged(); });
  };
  return (
    <section aria-label={t("Rules for folders and pages")}>
      <h2>{t("Rules for folders and pages")}</h2>
      <p>{t("Everyone who reads the wiki reads every folder, and whoever publishes does it anywhere, except where a rule here says otherwise. The owner reads and changes everything. A visitor reads nothing that is closed.")}</p>
      {rules.length > 0 && <div className="scroll-x"><table className="list">
        <thead><tr><th>{t("Folder or page")}</th><th>{t("Rule")}</th><th>{t("Who|of a rule")}</th><th><span className="hidden">{t("Actions")}</span></th></tr></thead>
        <tbody>{rules.map((one) => (
          <tr key={one.id}><td><code>{one.path}</code></td>
            <td>{one.mode === "read" ? t("Only these read it") : t("Everyone reads it, only these change it")}</td>
            <td>{who(one)}</td>
            <td><div className="actions">
              <button disabled={busy} onClick={() => { setPath(one.path); setMode(one.mode); setReaders(one.readers); setChosen(one.groups); }}>{t("Change|verb")}</button>
              <button disabled={busy} onClick={() => void run(async () => { await remove(`/closed/${one.id}`); if (one.path === path) clear(); onChanged(); })}>{t("Remove the rule")}</button>
            </div></td></tr>
        ))}</tbody>
      </table></div>}
      <Form className="panel stack" onSubmit={save}>
        <Field label={t("Folder or page")} required value={path} onChange={(event) => setPath(event.target.value)} placeholder={t("people/ or people/Salaries.md")} spellCheck={false} aria-describedby="rule-path" />
        <p className="quiet" id="rule-path">{rich("A folder ends in {slash}. The rule of a page goes with it when the page moves.", { slash: <code>/</code> })}</p>
        <fieldset><legend>{t("What the rule says")}</legend>
          <label className="choice"><input type="radio" name="rule-mode" checked={mode === "read"} onChange={() => setMode("read")} /> {t("Only some read it. For the others it is as if it did not exist.")}</label>
          <label className="choice"><input type="radio" name="rule-mode" checked={mode === "write"} onChange={() => setMode("write")} /> {t("Everyone reads it, and only some change it. The others propose, and one of these decides.")}</label>
        </fieldset>
        <Among legend={t("People and agents, besides the owner")} all={others} chosen={readers} onChange={setReaders} mark={agentWord} />
        <Among legend={t("Groups")} all={groups} chosen={chosen} onChange={setChosen} />
        {mode === "write" && <p className="quiet">{t("A rule gives nobody more than their role: a person who only proposes still proposes here.")}</p>}
        <div className="actions">
          <button disabled={busy}>{editing ? t("Save the rule") : t("Add the rule")}</button>
          {path && <button type="button" className="quiet-button" onClick={clear}>{t("Cancel")}</button>}
        </div>
        {error && <p className="problem" role="alert">{error}</p>}
      </Form>
    </section>
  );
}
