import "./presentation.css";
import { type CSSProperties, type MouseEvent, type TouchEvent, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import type { WikiDocument } from "./api.ts";
import { PageBody } from "./body.tsx";
import { DiagramsInPlace } from "./diagrams/in-place.ts";
import { DiagramView } from "./diagrams/view.tsx";
import { PRODUCT } from "./hooks.ts";
import { Icon, type IconName } from "./icons.tsx";
import { keyCommand, type PresentationCommand, swipeCommand } from "./presentation-controls.ts";
import { planSlides, type Slide } from "./presentation-plan.ts";
import { t } from "./words.ts";

interface Props { page: WikiDocument; html: string; wiki: string; onClose: () => void }

/** The reading page stays mounted beneath the dialog. Give its copy a private set of
 * fragment targets, including footnotes, and never change the address of the reader. */
function prepare(slides: Slide[]) {
  const anchors = new Map<string, number>();
  const template = document.createElement("template");
  const items = slides.map((slide, index) => {
    template.innerHTML = slide.html;
    if (slide.anchor && !anchors.has(slide.anchor)) anchors.set(slide.anchor, index);
    for (const node of template.content.querySelectorAll("[id]")) {
      anchors.set(node.id, index);
      node.id = "present-" + node.id;
    }
    const media = !!template.content.querySelector("img, .diagram-block, .mermaid-block, .embed, .figure, .picture");
    const html = template.innerHTML;
    for (const node of template.content.querySelectorAll("annotation, .katex-html, .figure-line")) node.remove();
    const words = template.content.textContent?.replace(/\s+/g, " ").trim() ?? "";
    const excerpt = words.length > 115 ? words.slice(0, 112).trimEnd() + "…" : words;
    const title = slide.continued ? t("{title} (continued)", { title: slide.title }) : slide.title;
    return { title, html, media, excerpt };
  });
  return { items, anchors };
}

function gestureStart(event: TouchEvent<HTMLElement>) {
  const touch = event.touches[0];
  if (event.touches.length !== 1 || !touch) return null;
  let horizontalScroll = false;
  for (let node = event.target as HTMLElement | null; node && node !== event.currentTarget; node = node.parentElement) {
    if (node.scrollWidth > node.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(node).overflowX)) {
      horizontalScroll = true;
      break;
    }
  }
  return { x: touch.clientX, y: touch.clientY, horizontalScroll, target: event.target, hasSelection: !!window.getSelection()?.toString() };
}

export function Presentation({ page, html, wiki, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const stage = useRef<HTMLElement>(null);
  const swipe = useRef<ReturnType<typeof gestureStart>>(null);
  const owned = useRef(false);
  const [fullscreen, setFullscreen] = useState(!!document.fullscreenElement);
  const [failure, setFailure] = useState(false);
  const [overview, showOverview] = useState(false);
  const [index, setIndex] = useState(0);
  const { items, anchors } = useMemo(() => prepare(planSlides(page.title, html)), [page.title, html]);
  const total = items.length;
  const slide = items[index]!;
  const count = t("Slide {index} of {total}", { index: index + 1, total });
  const canExpand = !!document.fullscreenEnabled;

  useLayoutEffect(() => {
    const el = dialog.current!;
    el.showModal();
    const changed = () => {
      const active = !!document.fullscreenElement;
      if (!active) owned.current = false;
      setFullscreen(active);
    };
    document.addEventListener("fullscreenchange", changed);
    return () => {
      document.removeEventListener("fullscreenchange", changed);
      if (owned.current && document.fullscreenElement === document.documentElement) void document.exitFullscreen().catch(() => undefined);
      el.close();
    };
  }, []);
  useLayoutEffect(() => {
    if (overview) {
      const current = dialog.current?.querySelector<HTMLButtonElement>('[aria-current="step"]');
      current?.focus({ preventScroll: true });
      current?.scrollIntoView({ block: "nearest" });
    } else {
      stage.current?.focus({ preventScroll: true });
      stage.current?.scrollTo(0, 0);
    }
  }, [index, overview]);

  function select(at: number) {
    setIndex(Math.min(total - 1, Math.max(0, at)));
    showOverview(false);
  }
  async function expand() {
    if (!canExpand) return;
    setFailure(false);
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else {
        owned.current = true;
        await document.documentElement.requestFullscreen();
      }
    } catch { owned.current = false; setFailure(true); }
  }
  function command(action: PresentationCommand) {
    switch (action) {
      case "next": select(index + 1); break;
      case "previous": select(index - 1); break;
      case "first": select(0); break;
      case "last": select(total - 1); break;
      case "fullscreen": void expand(); break;
      case "overview": showOverview(!overview); break;
      case "close": if (overview) showOverview(false); else onClose(); break;
    }
  }
  function follow(event: MouseEvent<HTMLElement>) {
    const link = (event.target as Element).closest("a[href]");
    if (!link) return;
    const href = link.getAttribute("href")!;
    if (!href.startsWith("#")) {
      // Keep a reference available without replacing the presentation.
      if (link instanceof HTMLAnchorElement && !link.hasAttribute("download")) {
        link.target = "_blank";
        link.rel = "noopener noreferrer";
        event.stopPropagation();
      }
      return;
    }
    event.preventDefault();
    let anchor = href.slice(1);
    try { anchor = decodeURIComponent(anchor); } catch { return; }
    const at = anchors.get(anchor);
    if (at === undefined) return;
    select(at);
    requestAnimationFrame(() => {
      const target = document.getElementById("present-" + anchor);
      if (target && stage.current?.contains(target)) target.scrollIntoView({ block: "nearest" });
      else stage.current?.scrollTo(0, 0);
    });
  }
  const button = (action: PresentationCommand, label: string, icon: IconName, disabled = false) => (
    <button className="icon-button" type="button" title={label} aria-label={label} disabled={disabled}
      aria-pressed={action === "overview" ? overview : undefined} onClick={() => action === "close" ? onClose() : command(action)}>
      <Icon name={icon} size={19} />
    </button>
  );
  return createPortal(<dialog className="presentation" ref={dialog} data-overview={overview}
    aria-label={t("Presentation of {title}", { title: page.title })}
    onCancel={(event) => { event.preventDefault(); command("close"); }}
    onKeyDown={(event) => {
      event.stopPropagation();
      const action = keyCommand(event.nativeEvent);
      const scroll = stage.current;
      if (scroll && event.target === scroll &&
        ((event.key === "ArrowDown" && scroll.scrollTop + scroll.clientHeight < scroll.scrollHeight - 1) ||
         (event.key === "ArrowUp" && scroll.scrollTop > 0))) return;
      if (!action || (overview && !["close", "fullscreen", "overview"].includes(action))) return;
      event.preventDefault();
      command(action);
    }}>
    <header className="presentation-header">
      <div className="presentation-name"><Icon name="present" size={20} /><span>{wiki || PRODUCT}</span><span>{page.title}</span></div>
      <div className="presentation-actions">
        {button("overview", overview ? t("Back to slides") : t("Slide overview"), "shortcuts")}
        {canExpand && button("fullscreen", fullscreen ? t("Exit full screen") : t("Full screen"), fullscreen ? "shrink" : "fullscreen")}
        {button("close", t("Exit presentation"), "close")}
      </div>
    </header>
    {overview ? <section className="presentation-overview" aria-labelledby="slide-index">
      <h1 id="slide-index">{t("Slide overview")}</h1>
      <ol>{items.map((one, at) => <li key={at}><button type="button" aria-current={index === at ? "step" : undefined} onClick={() => select(at)}>
        <span>{String(at + 1).padStart(2, "0")}</span><strong>{one.title}</strong>{one.excerpt && <small>{one.excerpt}</small>}
      </button></li>)}</ol>
    </section> : <section ref={stage} className="presentation-stage" tabIndex={-1} aria-label={count}
      onClick={follow} onTouchStart={(event) => { swipe.current = gestureStart(event); }}
      onTouchCancel={() => { swipe.current = null; }} onTouchEnd={(event) => {
        const start = swipe.current, end = event.changedTouches[0];
        swipe.current = null;
        if (!start || !end || event.touches.length) return;
        const action = swipeCommand(start, { x: end.clientX, y: end.clientY }, {
          ...start, hasSelection: start.hasSelection || !!window.getSelection()?.toString(),
        });
        if (action) command(action);
      }}>
      <article key={index} className="presentation-slide" aria-roledescription={t("Slide")} aria-label={slide.title}
        data-cover={page.kind === "page" && !slide.html.trim()} data-media={page.kind !== "page" || slide.media}>
        <h1>{slide.title}</h1>
        <DiagramsInPlace value={null}>
          {page.kind !== "page" ? <div className="sheet"><DiagramView {...page} /></div> :
            slide.html && <PageBody html={slide.html} path={page.path} links={page.links} followHash={false} />}
        </DiagramsInPlace>
      </article>
    </section>}
    <footer className="presentation-footer">
      <div className="presentation-progress" style={{ "--progress": ((index + 1) / total * 100) + "%" } as CSSProperties}><span /></div>
      {failure ? <span role="alert">{t("The browser could not switch full screen mode.")}</span> :
        <span className="presentation-hint">{overview ? t("Choose a slide or press Esc to return.") :
          canExpand ? t("← → Navigate · O Overview · F Full screen · Esc Exit") : t("← → Navigate · O Overview · Esc Exit")}</span>}
      <div className="presentation-step">
        {button("previous", t("Previous slide"), "previous", index === 0)}
        <span aria-hidden="true">{index + 1} / {total}</span>
        {button("next", t("Next slide"), "next", index === total - 1)}
      </div>
    </footer>
    <span className="hidden" role="status" aria-atomic="true">{overview ? t("Slide overview") : count + " · " + slide.title}</span>
  </dialog>, document.body);
}
