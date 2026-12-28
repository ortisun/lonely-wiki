import "bpmn-js/dist/assets/diagram-js.css";
import "bpmn-js/dist/assets/bpmn-js.css";
import "bpmn-js/dist/assets/bpmn-font/css/bpmn-embedded.css";
import Viewer from "bpmn-js/lib/Viewer";
import { useEffect, useRef, useState } from "react";

import type { OutgoingLink } from "../api.ts";
import { go } from "../router.tsx";
import { useTheme } from "../theme.ts";
import { t } from "../words.ts";
import { addressIn } from "./links.ts";

export const bpmnColors = (theme: string) =>
  theme === "dark" ? { defaultFillColor: "#252a34", defaultStrokeColor: "#c3c9d4", defaultLabelColor: "#e7e9ee" }
    : { defaultFillColor: "#ffffff", defaultStrokeColor: "#1b2230", defaultLabelColor: "#1b2230" };

export default function BpmnView({ title, content, links }: { title: string; content: string; links: readonly OutgoingLink[] }) {
  const place = useRef<HTMLDivElement>(null);
  const [theme] = useTheme();
  const [error, setError] = useState("");
  const [height, setHeight] = useState(240);
  useEffect(() => {
    const viewer = new Viewer({ container: place.current as HTMLElement, bpmnRenderer: bpmnColors(theme) } as never);
    let current = true;
    const fit = () => {
      const canvas = viewer.get("canvas") as any;
      canvas.resized();
      canvas.viewbox(false);
      const { inner, outer } = canvas.viewbox();
      // Room around the drawing, and below it for the mark of bpmn.io, which nothing may cover.
      const scale = Math.min(1.2, (outer.width - 48) / inner.width, (outer.height - 80) / inner.height);
      const [width, height] = [outer.width / scale, outer.height / scale];
      canvas.viewbox({ x: inner.x - (width - inner.width) / 2, y: inner.y - 24 / scale, width, height });
    };
    const observer = new ResizeObserver(() => { if (place.current?.clientWidth) fit(); });
    viewer.importXML(content).then(() => {
      if (!current) return;
      const canvas = viewer.get("canvas") as any;
      const { inner } = canvas.viewbox();
      const width = place.current?.clientWidth || 800;
      setHeight(Math.round(Math.min(640, Math.max(200, inner.height * Math.min(1.2, (width - 48) / inner.width) + 80))));
      // A shape whose name or documentation holds a link opens that document.
      for (const element of (viewer.get("elementRegistry") as any).getAll()) {
        const { name, documentation } = element.businessObject ?? {};
        const said = [name, ...(documentation ?? []).map((one: { text?: string }) => one.text)].join(" ");
        if (addressIn(said, links)) canvas.addMarker(element, "has-link");
      }
      (viewer.get("eventBus") as any).on("element.click", ({ element }: any) => {
        const { name, documentation } = element.businessObject ?? {};
        const address = addressIn([name, ...(documentation ?? []).map((one: { text?: string }) => one.text)].join(" "), links);
        if (address) go(address);
      });
      observer.observe(place.current as HTMLElement);
    }, (reason: Error) => current && setError(reason.message));
    return () => {
      current = false;
      observer.disconnect();
      viewer.destroy();
    };
  }, [content, links, theme]);
  return (
    <>
      {error && <p className="problem" role="alert">{t("The process cannot be drawn: {error}", { error })}</p>}
      <div className="bpmn" ref={place} style={{ height }} role="group" aria-label={title} />
    </>
  );
}
