// The day by which someone reads a page again. A page that says one is not trusted forever:
// when the day passes the page says so, and whoever reads it again sets the next day.
import { withReview } from "@lonely-wiki/core/review";
import { useState } from "react";

import { type WikiDocument, submit } from "./api.ts";
import { day, useAction } from "./hooks.ts";
import { go } from "./router.tsx";
import { t } from "./words.ts";

const pad = (value: number): string => String(value).padStart(2, "0");
/** A day as a page writes it, `2027-03-01`, in the calendar of the reader. */
const written = (date: Date): string => `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
export const today = (): string => written(new Date());
/** A day of the calendar as people read it. Noon, so that no time zone turns it into the day before. */
export const calendarDay = (iso: string): string => day(`${iso}T12:00:00`);
/** Whether the day of review of a document passed. */
export const isDue = (document: Pick<WikiDocument, "review_on">): boolean => document.review_on !== null && document.review_on <= today();

function ahead(months: number): string {
  const date = new Date();
  date.setMonth(date.getMonth() + months);
  return written(date);
}

/** Set the day of the next review of a page, or take it away. It is a change like any other, with its author in the history. */
export function ReviewPanel({ document, onClose, onChanged }: { document: WikiDocument; onClose: () => void; onChanged: () => void }) {
  const [next, setNext] = useState(document.review_on && document.review_on > today() ? document.review_on : ahead(6));
  const { busy, error, run } = useAction();
  const save = (date: string | null) => run(async () => {
    const result = await submit(
      date ? t("Read {title} again by {day}", { title: document.title, day: calendarDay(date) }) : t("No day to read {title} again", { title: document.title }),
      [{ action: "write", path: document.path, base_revision: document.revision, content: withReview(document.content, date) }], document.may_publish,
    );
    onChanged();
    onClose();
    if (result.status === "proposed") go(`/changes/${result.id}`);
  });
  return (
    <form className="panel" onSubmit={(event) => { event.preventDefault(); void save(next); }}>
      <label>{t("Read this page again by")}<input type="date" required min={today()} value={next} onChange={(event) => setNext(event.target.value)} autoFocus /></label>
      <p className="quiet">{t("The day goes in the front matter of the page, as `review`. When it passes, the page says that it may be out of date, and the upkeep lists it.")}</p>
      <div className="actions">
        <button className="primary" disabled={busy || !next}>{document.may_publish ? t("Save the day") : t("Propose the day")}</button>
        {document.review_on && <button type="button" disabled={busy} onClick={() => void save(null)}>{t("No day of review")}</button>}
        <button type="button" onClick={onClose}>{t("Cancel")}</button>
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
    </form>
  );
}
