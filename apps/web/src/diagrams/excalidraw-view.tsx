import "./assets.ts";
import { FONT_FAMILY, exportToCanvas, exportToSvg, restore } from "@excalidraw/excalidraw";
import { useEffect, useRef, useState } from "react";

import type { OutgoingLink } from "../api.ts";
import { useTheme } from "../theme.ts";
import { t } from "../words.ts";
import { addressIn } from "./links.ts";

const fontNames = new Map<number, string>(Object.entries(FONT_FAMILY).map(([name, id]) => [id, name]));

/**
 * Whether the fonts of Excalidraw are in this document, to be loaded when a text needs them.
 * Excalidraw puts them there when it draws on a canvas and has no call that does only that,
 * so it is asked, once, for a canvas of nothing. False when that did not bring them, as
 * another version of Excalidraw might not.
 */
let registered: Promise<boolean> | null = null;
const fontsRegistered = (): Promise<boolean> => (registered ??= exportToCanvas({ elements: [], getDimensions: () => ({ width: 1, height: 1, scale: 1 }) })
  .then(() => [...document.fonts].some((face) => face.family.replace(/["']/g, "") === "Excalifont"), () => false));

/** Load the fonts that these texts are written in. False when the document does not have the fonts of Excalidraw. */
async function fontsHere(texts: readonly { fontFamily: number; fontSize: number; text: string }[]): Promise<boolean> {
  if (!await fontsRegistered()) return false;
  await Promise.all(texts.map((one) => document.fonts.load(`${one.fontSize}px "${fontNames.get(one.fontFamily) ?? "Excalifont"}"`, one.text).catch(() => [])));
  return true;
}

export default function ExcalidrawView({ title, content, links }: { title: string; content: string; links: readonly OutgoingLink[] }) {
  const place = useRef<HTMLDivElement>(null);
  const [theme] = useTheme();
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    void (async () => {
      try {
        // `restore` completes what a file made by hand or by an agent leaves out.
        const read = JSON.parse(content) as Parameters<typeof restore>[0];
        // The drawing goes into this page, so it is drawn with the fonts of the page, which are
        // loaded first: the texts are then measured with the letters that draw them. Without
        // `skipInliningFonts` Excalidraw copies each font into the drawing, for a file that
        // leaves the page. To make the copy smaller it runs code that it writes as text, which
        // the Content-Security-Policy of the wiki refuses: it then says "Skipped glyph
        // subsetting" in the console for each font, and copies the font whole. That is still
        // what happens when the fonts could not be put in the document.
        const here = await fontsHere(restore(read, null, null).elements.filter((element) => element.type === "text"));
        if (!current) return;
        const { elements, appState, files } = restore(read, null, null, { repairBindings: true, refreshDimensions: true });
        const addresses = new Map(elements.map((element) => [element.id, addressIn(element.link, links)]));
        const svg = await exportToSvg({
          elements: elements.filter((element) => !element.isDeleted),
          appState: { ...appState, exportBackground: false, exportWithDarkMode: theme === "dark" }, files, exportPadding: 16,
          ...(here ? { skipInliningFonts: true as const } : {}),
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
