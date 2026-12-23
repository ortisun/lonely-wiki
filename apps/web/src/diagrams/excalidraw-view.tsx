import "./assets.ts";
import { exportToSvg, restore } from "@excalidraw/excalidraw";
import { useEffect, useRef, useState } from "react";

import type { OutgoingLink } from "../api.ts";
import { useTheme } from "../theme.ts";
import { t } from "../words.ts";
import { addressIn } from "./links.ts";

export default function ExcalidrawView({ title, content, links }: { title: string; content: string; links: readonly OutgoingLink[] }) {
  const place = useRef<HTMLDivElement>(null);
  const [theme] = useTheme();
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    void (async () => {
      try {
        // `restore` completes what a file made by hand or by an agent leaves out.
        const { elements, appState, files } = restore(JSON.parse(content), null, null, { repairBindings: true, refreshDimensions: true });
        const addresses = new Map(elements.map((element) => [element.id, addressIn(element.link, links)]));
        const svg = await exportToSvg({
          elements: elements.filter((element) => !element.isDeleted),
          appState: { ...appState, exportBackground: false, exportWithDarkMode: theme === "dark" }, files, exportPadding: 16,
        });
        if (!current) return;
        for (const anchor of svg.querySelectorAll("a")) {
          const address = addressIn(decodeURIComponent(anchor.getAttribute("href") ?? ""), links);
          if (address) anchor.setAttribute("href", address);
          else if (!/^https?:/.test(anchor.getAttribute("href") ?? "")) anchor.removeAttribute("href");
          anchor.removeAttribute("target");
        }
        svg.setAttribute("role", addresses.size && [...addresses.values()].some(Boolean) ? "group" : "img");
        svg.setAttribute("aria-label", title);
        svg.style.maxWidth = "100%";
        svg.style.height = "auto";
        place.current?.replaceChildren(svg);
        setError("");
      } catch (reason) {
        if (current) setError(reason instanceof Error ? reason.message : String(reason));
      }
    })();
    return () => { current = false; };
  }, [content, links, theme, title]);
  return (
    <>
      {error && <p className="problem" role="alert">{t("The drawing cannot be shown: {error}", { error })}</p>}
      <div className="drawing" ref={place} />
    </>
  );
}
