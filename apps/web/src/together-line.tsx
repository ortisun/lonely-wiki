// The line under the bar of an editor that says who else writes the text, and what happened to
// the document meanwhile. It says nothing while a person writes alone in a session.
import { useState } from "react";

import { Icon } from "./icons.tsx";
import { COLORS, type Shared, others } from "./together-state.ts";
import { rich, t } from "./words.ts";

const strong = (words: React.ReactNode) => <strong>{words}</strong>;

function said(shared: Shared): React.ReactNode {
  const { news } = shared;
  if (!news) return null;
  if (news.what === "published") return rich("<strong>{name}</strong> published this text. You go on from that version.", { name: news.by, strong });
  if (news.what === "proposed") return rich("<strong>{name}</strong> proposed this text for review. You go on writing.", { name: news.by, strong });
  return rich("<strong>{name}</strong> published another version of this document outside this session. Saving joins it with this text.", { name: news.by, strong });
}

export function TogetherLine({ shared, listed }: { shared: Shared; listed: string[] }) {
  const [hidden, setHidden] = useState(0);
  const here = others(shared).filter(person => !listed.includes(person.name));
  const state = shared.stage === "away" ? t("The connection dropped. Go on writing: your words join the others' when it returns, and saving waits for it.")
    : shared.stage === "ended" ? (shared.why === "access"
      ? t("This session ended for you, because your access to this document changed. Your text is still here.")
      : t("The others saved and left while this window was away. Your text is here, and saving joins it with theirs."))
      : shared.stage === "alone" && shared.why === "full" ? t("Twenty windows already write this text, so you write alone. Saving joins your text with theirs.") : "";
  const news = shared.news && shared.news.at !== hidden ? said(shared) : null;
  if (!here.length && !state && !news) return null;
  return (
    <div className="together-line">
      {here.length > 0 && (
        <p>{t("Writing this with")} {here.map((one) => (
          // The color is the one of the cursor of that person in the text. The name says who it is.
          <span className="who" key={one.name}><i style={{ background: COLORS[one.color % COLORS.length] }} aria-hidden="true" />{one.name}</span>
        ))}</p>
      )}
      {/* Said to a screen reader when it changes, without taking the keyboard from the text. */}
      <p role="status">{state}{state && news ? " " : ""}{news}
        {news && <button type="button" className="quiet-button icon-only" aria-label={t("Hide this notice")} title={t("Hide this notice")} onClick={() => setHidden(shared.news?.at ?? 0)}><Icon name="close" size={14} /></button>}</p>
    </div>
  );
}
