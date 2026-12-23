import "./assets.ts";
import "@excalidraw/excalidraw/index.css";
import { CaptureUpdateAction, Excalidraw, FONT_FAMILY, restore, serializeAsJSON } from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import { useMemo, useRef } from "react";

import { useTheme } from "../theme.ts";
import { language } from "../words.ts";
import type { EditProps } from "./edit.tsx";

type Elements = ReturnType<typeof restore>["elements"];

const fontNames = new Map<number, string>(Object.entries(FONT_FAMILY).map(([name, id]) => [id, name]));
const versions = (elements: readonly { id: string; version: number }[], background: string): string =>
  `${elements.map(({ id, version }) => `${id}:${version}`).join()}|${background}`;

export default function ExcalidrawEdit({ content, onChange }: EditProps) {
  const [theme] = useTheme();
  const initial = useMemo(() => restore(JSON.parse(content), null, null, { repairBindings: true }), []);
  // Excalidraw reports the pointer and the selection too; only another version is a change.
  // Null while the drawing settles, when what it reports is not the work of the person.
  const known = useRef<string | null>(null);

  /** Measure the texts again once their fonts are here, or a file made by an agent cuts its words. */
  const settle = async (api: ExcalidrawImperativeAPI) => {
    const texts = initial.elements.filter((element) => element.type === "text");
    await Promise.all(texts.map((element) =>
      document.fonts.load(`${element.fontSize}px "${fontNames.get(element.fontFamily) ?? "Excalifont"}"`, element.text).catch(() => [])));
    const { elements }: { elements: Elements } = restore({ elements: initial.elements }, null, null, { repairBindings: true, refreshDimensions: true });
    api.updateScene({ elements, captureUpdate: CaptureUpdateAction.NEVER });
    // The report of this update comes in the next frame.
    requestAnimationFrame(() => requestAnimationFrame(() => {
      known.current = versions(api.getSceneElements(), api.getAppState().viewBackgroundColor);
    }));
  };
  return (
    <div className="edit-canvas">
      <Excalidraw
        theme={theme}
        langCode={language === "pt" ? "pt-BR" : "en"}
        initialData={{ ...initial, scrollToContent: true }}
        excalidrawAPI={(api) => { if (known.current === null) setTimeout(() => void settle(api), 100); }}
        validateEmbeddable={false}
        UIOptions={{ canvasActions: { loadScene: false, saveToActiveFile: false, toggleTheme: false } }}
        onChange={(elements, appState, files) => {
          if (known.current === null) return;
          const live = elements.filter((element) => !element.isDeleted);
          const next = versions(live, appState.viewBackgroundColor);
          if (next === known.current) return;
          known.current = next;
          onChange(`${serializeAsJSON(live, appState, files, "local")}\n`);
        }}
      />
    </div>
  );
}
