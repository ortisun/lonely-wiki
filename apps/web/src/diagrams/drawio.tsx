// draw.io runs as a service of the installation, in a frame of its own origin. The diagram
// goes to the frame by a message and comes back the same way; the service stores nothing.
import { createContext, useContext, useEffect, useRef, useState } from "react";

import { useScreenTheme, useTheme } from "../theme.ts";
import { language, rich, t } from "../words.ts";
import type { EditProps } from "./edit.tsx";

export const DrawioAddress = createContext<string | null>(null);

const COMMON = { embed: "1", proto: "json", spin: "1", stealth: "1", offline: "1", pwa: "0", lang: language === "pt" ? "pt-br" : "en" };

function Frame({ content, title, editing, onChange }: { content: string; title: string; editing: boolean; onChange?: (xml: string) => void }) {
  const address = useContext(DrawioAddress);
  const frame = useRef<HTMLIFrameElement>(null);
  // The frame draws for its theme and nothing outside can change what it drew. So a diagram that is
  // read loads again in the light theme for the button Print, and the editor keeps the theme of the screen.
  const onScreen = useScreenTheme();
  const [onPaper] = useTheme();
  const theme = editing ? onScreen : onPaper;
  const [ready, setReady] = useState(false);
  // Which frame has drawn its diagram: the button Print waits for it.
  const key = `${theme}:${editing ? "" : content}`;
  const [drawn, setDrawn] = useState<string | null>(null);
  const shown = useRef(key);
  shown.current = key;
  const latest = useRef(content);
  const report = useRef(onChange);
  report.current = onChange;
  if (!editing) latest.current = content;

  useEffect(() => {
    if (!address) return;
    const origin = new URL(address).origin;
    const send = (message: unknown) => frame.current?.contentWindow?.postMessage(JSON.stringify(message), origin);
    const listen = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow || event.origin !== origin || typeof event.data !== "string") return;
      let message: { event?: string; xml?: string };
      try {
        message = JSON.parse(event.data);
      } catch {
        return;
      }
      if (message.event === "init") {
        send({ action: "load", xml: latest.current, autosave: editing ? 1 : 0, noExitBtn: 1, noSaveBtn: 1, saveAndExit: "0" });
        setReady(true);
      }
      if (message.event === "load") setDrawn(shown.current);
      if ((message.event === "autosave" || message.event === "save") && message.xml) {
        latest.current = message.xml;
        report.current?.(message.xml);
      }
    };
    addEventListener("message", listen);
    return () => removeEventListener("message", listen);
  }, [address, editing]);

  if (!address) {
    return <p className="notice">{rich("draw.io is not connected, so this diagram cannot be drawn. Run {command} and start the wiki with {variable}.", {
      command: <code>docker compose up -d drawio</code>, variable: <code>DRAWIO_URL=http://localhost:8088</code>,
    })}</p>;
  }
  const options = new URLSearchParams({
    ...COMMON, dark: theme === "dark" ? "1" : "0", ...(editing ? { libraries: "1" } : { chrome: "0", nav: "1", pv: "0", grid: "0" }),
  });
  return (
    <>
      {!ready && <p className="quiet diagram-wait">{t("Waiting for draw.io at {host}…", { host: new URL(address).host })}</p>}
      <iframe key={key} ref={frame} title={title} className={editing ? "edit-canvas" : "drawio"} data-drawn={drawn === key ? "" : undefined}
        src={`${address.replace(/\/$/, "")}/?${options}`} />
      {/* Printed from the menu of the browser in the dark theme, the frame has no time to load again, and what it drew for a dark ground does not read on paper. */}
      {!editing && <p className="on-paper from-dark">{t("draw.io drew this diagram for the dark theme. The Print button of the document draws it for paper.")}</p>}
    </>
  );
}

export const DrawioView = ({ title, content }: { title: string; content: string }) => <Frame title={title} content={content} editing={false} />;
export const DrawioEdit = ({ content, onChange }: EditProps) => <Frame title={t("The editor of draw.io")} content={content} editing onChange={onChange} />;
