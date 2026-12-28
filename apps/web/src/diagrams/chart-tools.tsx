import { useEffect, useMemo, useState } from "react";
import type { PageHandle } from "../visual/handle.ts";
import { Picker } from "../controls.tsx";
import { t } from "../words.ts";
import { assetChanges, effectChange, targets, type Target } from "./chart-edit.ts";
import { MOTIONS, MOTION_FAMILIES, type Motion, type Easing, ease, motionClip, motionTransform } from "./chart-motion.ts";
import index from "./chart-catalog.json";
import "./chart-tools.css";

type Family = keyof typeof MOTION_FAMILIES;
type SetName = keyof typeof index.sets;
const perPage = 10;

function Preview({ motion, hide, easing }: { motion: Motion | ""; hide: boolean; easing: Easing }) {
  const [replay, setReplay] = useState(0);
  const [progress, setProgress] = useState(1);
  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setProgress(1);
      return;
    }
    const start = performance.now();
    let frame: number;
    function step(now: number) {
      const elapsed = Math.max(0, now - start);
      const p = ease(easing, Math.min(elapsed / 1000, 1));
      setProgress(elapsed >= 1250 ? 1 : hide ? 1 - p : p);
      if (elapsed < (hide ? 1250 : 1000)) frame = requestAnimationFrame(step);
    }
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [motion, hide, easing, replay]);
  const pose = motion && { style: motion, progress };
  return <button className="motion-demo" type="button" onClick={() => setReplay(replay + 1)}>
    <svg viewBox="0 0 120 64" width="120" height="64" aria-hidden="true">
      <g transform="translate(42 14)">
        <g opacity={progress} transform={pose ? motionTransform(pose, 36, 36) : undefined} clipPath={pose ? motionClip(pose) || undefined : undefined}>
          <rect width="36" height="36" rx="9" fill="currentColor" />
          <path d="M8 18H28M18 8V28" stroke="var(--on-accent)" strokeWidth="3" />
        </g>
      </g>
    </svg>
    {t("Replay effect")}
  </button>;
}

function Assets({ choose }: { choose: (name: SetName, id: string) => void }) {
  const [group, setGroup] = useState<SetName>("stencils");
  const [query, search] = useState("");
  const [page, setPage] = useState(0);
  const matches = useMemo(() => {
    const words = query.toLowerCase().trim().split(/\s+/);
    const entries = Object.entries(index.sets) as [SetName, { items: Record<string, string[]> }][];
    return entries.flatMap(([name, set]) => {
      if (!query.trim() && name !== group) return [];
      return Object.entries(set.items).flatMap(([id, [title, tags]]) => {
        const haystack = [name, id, title, tags].join(" ").toLowerCase();
        return words.every((word) => haystack.includes(word)) ? [{ name, id, title }] : [];
      });
    });
  }, [group, query]);
  return <>
    <div className="motion-row">
      <Picker label={t("Asset set")} value={group} options={Object.keys(index.sets).map((value) => ({ value, label: value }))}
        onChange={(value) => { setGroup(value as SetName); search(""); setPage(0); }} />
      <label>{t("Search all sets")}<input type="search" placeholder="Salesforce, Jira, BPMN" value={query}
        onChange={(e) => { search(e.target.value); setPage(0); }} /></label>
      <button type="button" disabled={page === 0} onClick={() => setPage(page - 1)} aria-label={t("Previous results")}>‹</button>
      <span aria-live="polite">{matches.length ? `${page + 1} / ${Math.ceil(matches.length / perPage)}` : t("No matches")}</span>
      <button type="button" disabled={(page + 1) * perPage >= matches.length} onClick={() => setPage(page + 1)} aria-label={t("Next results")}>›</button>
    </div>
    <div className="motion-grid">
      {matches.slice(page * perPage, (page + 1) * perPage).map(({ name, id, title }) => (
        <button type="button" key={name + "." + id} onClick={() => choose(name, id)} title={name + "." + id}>
          {name === "stencils" && <svg width="28" height="28" viewBox="0 0 100 100" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="5">
            {index.stencils[id as keyof typeof index.stencils]?.map((path) => <path key={path} d={path} />)}
          </svg>}
          <span>{title}<small>{name}.{id}</small></span>
        </button>
      ))}
    </div>
  </>;
}

export default function ChartTools({ text }: { text: { current: PageHandle | null } }) {
  const [panel, setPanel] = useState<{ source: string; line: Target } | null>(null);
  const [motion, setMotion] = useState<Motion | "">("rise");
  const [family, setFamily] = useState<Family>("Travel");
  const [easing, setEasing] = useState<Easing | "">("");
  const [issue, warn] = useState("");
  const families = { Travel: t("Travel"), Scale: t("Scale"), Rotation: t("Rotation"), Elastic: t("Elastic"), Paths: t("Paths"), Wipes: t("Wipes") };
  function pick(source: string, line: Target) {
    warn("");
    setPanel({ source, line });
    const style = line.text.match(/\bmotion(?:=|:\s*)"?([\w-]+)/)?.[1];
    const curve = line.text.match(/\beasing(?:=|:\s*)"?([\w-]+)/)?.[1];
    setEasing(curve && index.easing.includes(curve) ? curve as Easing : "");
    setMotion(style && Object.hasOwn(MOTIONS, style) ? style as Motion : "");
    setFamily((Object.keys(families) as Family[]).find((name) => MOTION_FAMILIES[name].some((id) => id === style)) ?? "Travel");
  }
  function open(kind: Target["kind"]) {
    const view = text.current?.view;
    if (!view) return;
    warn("");
    if (panel?.line.kind === kind) { setPanel(null); return; }
    const source = view.state.doc.toString();
    const options = targets(source).filter((item) => item.kind === kind);
    const at = view.state.doc.lineAt(view.state.selection.main.head).from;
    const line = options.find((item) => item.from === at) ?? options[0];
    if (line) pick(source, line);
    else {
      setPanel(null);
      warn(kind === "action" ? t("Use a one-line reveal or hide action to choose an effect.") : t("Use a one-line appearance with shape or asset to choose a drawing."));
    }
  }
  function apply(set?: SetName, id?: string) {
    const view = text.current?.view;
    if (!panel || !view) return;
    if (view.state.doc.toString() !== panel.source) {
      setPanel(null);
      warn(t("The story changed. Open the picker again."));
      return;
    }
    const changes = set && id ? assetChanges(panel.source, panel.line, set, id, index.sets[set].version)
      : [effectChange(panel.line, motion, easing)];
    if (!changes) { warn(t("Add the import in the source before choosing this drawing.")); return; }
    view.dispatch({ changes, scrollIntoView: true });
    view.focus();
    setPanel(null);
    warn("");
  }
  const hide = /^\s*(?:-\s+hide:|<hide\s)/.test(panel?.line.text ?? "");
  return <div className="story-tools" onKeyDown={(event) => {
    if (event.key === "Escape" && panel) { event.stopPropagation(); setPanel(null); text.current?.view.focus(); }
  }}>
    <div className="motion-row">
      <strong>chart++</strong>
      <button type="button" aria-expanded={panel?.line.kind === "action"} onClick={() => open("action")}>{t("Motion effects")}</button>
      <button type="button" aria-expanded={panel?.line.kind === "appearance"} onClick={() => open("appearance")}>{t("Shapes and logos")}</button>
      {issue && <span role="alert" className="problem">{issue}</span>}
    </div>
    {panel && <div className="story-options">
      <Picker label={t("Edit line")} value={String(panel.line.from)}
        options={targets(panel.source).filter((item) => item.kind === panel.line.kind).map((item) => ({
          value: String(item.from), label: item.text.trim(),
        }))}
        onChange={(value) => {
          const next = targets(panel.source).find((item) => item.from === Number(value));
          if (next) pick(panel.source, next);
        }} />
      {panel.line.kind === "action" ? <div className="motion-row">
        <Picker label={t("Effect family")} value={family} options={Object.entries(families).map(([value, label]) => ({ value, label }))}
          onChange={(value) => { setFamily(value as Family); setMotion(MOTION_FAMILIES[value as Family][0]); }} />
        <Picker label={t("Motion effect")} value={motion}
          options={[{ value: "", label: t("Fade only") }, ...MOTION_FAMILIES[family].map((value) => ({ value, label: MOTIONS[value] }))]}
          onChange={(value) => setMotion(value as Motion | "")} />
        <Picker label={t("Timing curve")} value={easing}
          options={[{ value: "", label: t("Automatic timing") }, ...index.easing.map((value) => ({ value, label: value }))]}
          onChange={(value) => setEasing(value as Easing | "")} />
        <Preview motion={motion} hide={hide} easing={easing || (hide ? "ease-in" : "ease-out")} />
        <button type="button" className="primary" onClick={() => apply()}>{t("Apply effect")}</button>
      </div> : <Assets choose={apply} />}
    </div>}
  </div>;
}
