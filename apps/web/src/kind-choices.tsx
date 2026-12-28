import { KINDS, type Kind } from "@lonely-wiki/core/kinds";
import { kindName } from "./kind-names.ts";
import { t } from "./words.ts";

// Small drawings of the eight kinds, using the same ink and paper in both themes.
const drawings = {
  page: <><path d="M12 3h16l8 8v26H12z M28 3v9h8" /><path className="ink" d="M17 12h6m-6 7h14m-14 5h14m-14 5h8" /></>,
  "lonely-chart": <><path d="M9 5v24h31 M14 35h21" /><path className="ink" d="M16 24v-7m7 7V8m7 16V13m7 11V5" strokeWidth="4" /></>,
  excalidraw: <><path d="M5 32Q12 9 21 13T16 30Q8 34 15 24T32 30Q33 34 43 28" /><path className="ink" d="M25 17 37 4l5 5-13 12-6 2z M34 8l4 4" /></>,
  drawio: <><path d="M13 13v7h22v7M13 20v7 M24 20v-6" /><path className="ink" d="M6 27h14v8H6z M28 27h14v8H28z M6 5h14v8H6z M24 6l5 4-5 4-5-4z" /></>,
  bpmn: <><path d="M11 20h6m14 0h6M24 13V6h12M24 27v7h12" /><path className="ink" d="M11 20a4 4 0 1 1-8 0 4 4 0 0 1 8 0M17 20l7-7 7 7-7 7z M36 3h8v6h-8z M36 31h8v6h-8zM41 20a2 2 0 1 1-4 0 2 2 0 0 1 4 0" /></>,
  mermaid: <><path strokeDasharray="3 3" d="M10 11v25M24 11v25M38 11v25" /><path className="ink" d="M5 4h10v7H5zM19 4h10v7H19zM33 4h10v7H33z M10 18h14l-3-3 M24 25h14l-3-3M38 32H10l3-3" /></>,
  image: <><rect x="5" y="6" width="38" height="28" rx="3" /><path className="ink" d="M6 29l10-10 7 7 9-11 10 12M20 14a3 3 0 1 1-6 0 3 3 0 1 1 6 0" /></>,
  file: <><path d="M8 6h12l5 5h14v6H10L6 33h33l4-16h-4M8 6v19" /><path className="ink" d="M16 23h12m-13 5h8" /></>,
};

export function KindChoices({ value, onChange }: { value: Kind; onChange: (kind: Kind) => void }) {
  return <fieldset className="kind-choices">
    <legend>{t("Kind")}</legend>
    <div>
      {KINDS.map(({ kind, extensions }) => <label key={kind}>
        <input type="radio" name="kind" checked={value === kind} onChange={() => onChange(kind)} />
        <svg viewBox="0 0 48 40" width="48" height="40" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" aria-hidden="true">{drawings[kind]}</svg>
        <span>{kindName(kind)}</span>
        <small aria-hidden="true">{extensions.slice(0, 2).join("  ")}{extensions.length > 2 && "  +" + (extensions.length - 2)}</small>
      </label>)}
    </div>
  </fieldset>;
}
