import { useLayoutEffect, useRef, useState } from "react";

import { Icon } from "./icons.tsx";
import { readingPercent, secondsToRead, wordCount } from "./reading-stats.ts";
import { plural, t } from "./words.ts";

function duration(words: number): string {
  const seconds = secondsToRead(words);
  return seconds < 60 ? t("{seconds} sec", { seconds }) : t("{minutes} min", { minutes: Math.ceil(seconds / 60) });
}

/** Count the page once per revision. Its height can change later as diagrams and images load. */
export function ReadingStats({ revision }: { revision: number }) {
  const strip = useRef<HTMLDivElement>(null);
  const [words, setWords] = useState(0);
  const [percent, setPercent] = useState<number | null>(null);
  useLayoutEffect(() => {
    const body = strip.current?.parentElement?.querySelector<HTMLElement>(".prose");
    if (!body) return;
    const copy = body.cloneNode(true) as HTMLElement;
    copy.querySelectorAll(".embed, .mermaid-block, .diagram-block, .waiting, .katex, svg, math, button, [hidden], [aria-hidden=true]").forEach((el) => el.replaceWith(" "));
    copy.querySelectorAll("p, li, td, th, br, h1, h2, h3, h4, h5, h6").forEach((el) => el.after(" "));
    setWords(wordCount(copy.textContent));
    let frame = 0;
    const measure = () => {
      frame = 0;
      setPercent(readingPercent(window.scrollY, body.getBoundingClientRect().bottom, window.innerHeight));
    };
    const schedule = () => { if (!frame) frame = requestAnimationFrame(measure); };
    const observer = new ResizeObserver(schedule);
    observer.observe(body);
    if (strip.current) observer.observe(strip.current);
    const header = body.closest("article")?.querySelector(".document-head");
    if (header) observer.observe(header);
    window.addEventListener("scroll", schedule);
    window.addEventListener("resize", schedule);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
    };
  }, [revision]);
  const left = Math.ceil(words * (100 - (percent ?? 0)) / 100);
  const seconds = secondsToRead(left);
  const remaining = !seconds ? t("End of text") : seconds < 60
    ? plural(seconds, "{count} sec left", "{count} secs left")
    : plural(Math.ceil(seconds / 60), "{count} min left", "{count} mins left");
  return (
    <div ref={strip} className="reading-stats" hidden={!words} title={t("Estimated at 200 words per minute. Progress follows your scroll position.")}>
      <span><Icon name="recent" />{t("{time} read", { time: duration(words) })}</span>
      <span className="quiet">{plural(words, "{count} word", "{count} words")}</span>
      {percent !== null && <>
        <span className="reading-left"><strong>{percent}%</strong>{remaining}</span>
        <div className="reading-track" role="progressbar" aria-label={t("Reading progress")} aria-valuenow={percent}
          aria-valuetext={t("{percent}% · {remaining}", { percent, remaining })}>
          <div style={{ width: percent + "%" }} />
        </div>
      </>}
    </div>
  );
}
