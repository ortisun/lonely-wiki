import "bpmn-js/dist/assets/diagram-js.css";
import "bpmn-js/dist/assets/bpmn-js.css";
import "bpmn-js/dist/assets/bpmn-font/css/bpmn-embedded.css";
import Modeler from "bpmn-js/lib/Modeler";
import { useEffect, useRef, useState } from "react";

import { useTheme } from "../theme.ts";
import { t } from "../words.ts";
import { bpmnColors } from "./bpmn-view.tsx";
import type { EditProps } from "./edit.tsx";

interface Selected {
  element: any;
  name: string;
  documentation: string;
}

export default function BpmnEdit({ content, onChange }: EditProps) {
  const place = useRef<HTMLDivElement>(null);
  const modeler = useRef<Modeler | null>(null);
  const latest = useRef(content);
  const report = useRef(onChange);
  report.current = onChange;
  const [theme] = useTheme();
  const [selected, setSelected] = useState<Selected | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    const instance = new Modeler({ container: place.current as HTMLElement, bpmnRenderer: bpmnColors(theme) } as never);
    modeler.current = instance;
    let current = true;
    instance.importXML(latest.current).then(() => {
      if (current) (instance.get("canvas") as any).zoom("fit-viewport", "auto");
    }, (reason: Error) => current && setError(reason.message));
    instance.on("commandStack.changed", () => {
      void instance.saveXML({ format: true }).then(({ xml }) => {
        if (!current || !xml) return;
        latest.current = xml;
        report.current(xml);
      });
    });
    instance.on("selection.changed", ({ newSelection }: any) => {
      const element = newSelection.length === 1 ? newSelection[0] : null;
      const object = element?.businessObject;
      setSelected(object ? { element, name: object.name ?? "", documentation: object.documentation?.[0]?.text ?? "" } : null);
    });
    return () => {
      current = false;
      instance.destroy();
    };
  }, [theme]);

  const document = (text: string) => {
    if (!selected || !modeler.current) return;
    setSelected({ ...selected, documentation: text });
    const moddle = modeler.current.get("moddle") as any;
    (modeler.current.get("modeling") as any).updateProperties(selected.element, {
      documentation: text ? [moddle.create("bpmn:Documentation", { text })] : [],
    });
  };
  return (
    <div className="edit-split">
      {error && <p className="problem" role="alert">{t("The process cannot be opened: {error}", { error })}</p>}
      <div className="edit-canvas bpmn-edit" ref={place} />
      <div className="element-note">
        {selected ? (
          <label>
            {selected.name ? t("Documentation of {name}", { name: selected.name }) : t("Documentation of the selected element")}
            <textarea rows={2} value={selected.documentation} onChange={(event) => document(event.target.value)}
              placeholder={t("What it does. [[Page]] links it to a page.")} />
          </label>
        ) : <p className="quiet">{t("Select an element to describe it and link it to a page.")}</p>}
      </div>
    </div>
  );
}
