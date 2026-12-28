// The day by which someone reads a page again. A page that says one is not trusted forever:
// when the day passes the page says so, and whoever reads it again sets the next day.
import { parseDate, type CalendarDate } from "@internationalized/date";
import { Button, Calendar, CalendarCell, CalendarGrid, CalendarHeading, DateField, DateInput, DateSegment, Label } from "react-aria-components";
import { withReview } from "@lonely-wiki/core/review";
import { useId, useState } from "react";

import { type WikiDocument, submit } from "./api.ts";
import { day, useAction } from "./hooks.ts";
import { Icon } from "./icons.tsx";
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

/** Set the day of the next review of a page, or take it away. It is a change like any other, with its author in the history. */
export function ReviewPanel({ document, onClose, onChanged }: { document: WikiDocument; onClose: () => void; onChanged: () => void }) {
  const dateError = useId();
  const minimum = parseDate(today());
  const [next, setNext] = useState<CalendarDate | null>(() =>
    document.review_on && document.review_on > today() ? parseDate(document.review_on) : minimum.add({ months: 6 }));
  const [focused, focus] = useState(next!);
  const valid = next && next.compare(minimum) >= 0;
  const choose = (date: CalendarDate | null) => {
    setNext(date);
    if (date && date.compare(minimum) >= 0) focus(date);
  };
  const shortcuts = [
    { label: t("Today"), date: minimum },
    { label: t("In one week"), date: minimum.add({ weeks: 1 }) },
    ...[1, 3, 6, 12].map((months) => ({
      label: months === 1 ? t("In one month") : t("In {months} months", { months }),
      date: minimum.add({ months }),
    })),
  ];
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
    <form noValidate className="panel review-panel" onSubmit={(event) => { event.preventDefault(); if (valid) void save(next.toString()); }}>
      <div className="review-layout">
        <div className="review-options">
          <DateField validationBehavior="aria" isInvalid={!valid} aria-describedby={!valid ? dateError : undefined} value={next} minValue={minimum} onChange={choose} isRequired isDisabled={busy}>
            <Label>{t("Read this page again by")}</Label>
            <div className="day-input"><Icon name="calendar" size={18} /><DateInput>
              {(segment) => <DateSegment segment={segment} />}
            </DateInput></div>
          </DateField>
          {!valid && <span id={dateError} className="field-issue" role="alert"><Icon name="alert" />{t("Choose today or a later date.")}</span>}
          <div className="date-shortcuts">
            {shortcuts.map(({ label, date }) => <button type="button" key={label} disabled={busy}
              aria-pressed={next?.compare(date) === 0} onClick={() => choose(date)}>{label}</button>)}
          </div>
        </div>
        <Calendar className="month" aria-label={t("Schedule review")} autoFocus isDisabled={busy}
          minValue={minimum} value={valid ? next : null} onChange={choose} focusedValue={focused} onFocusChange={focus}>
          <div className="month-bar">
            <Button slot="previous" className="icon-button"><Icon name="chevron" /></Button>
            <CalendarHeading />
            <Button slot="next" className="icon-button"><Icon name="chevron" /></Button>
          </div>
          <CalendarGrid weekdayStyle="short">{(date) => <CalendarCell date={date} className="day" />}</CalendarGrid>
        </Calendar>
      </div>
      <p className="quiet">{t("The day goes in the front matter of the page, as `review`. When it passes, the page says that it may be out of date, and the upkeep lists it.")}</p>
      <div className="actions">
        <button className="primary" disabled={busy || !valid}>{document.may_publish ? t("Save the day") : t("Propose the day")}</button>
        {document.review_on && <button type="button" disabled={busy} onClick={() => void save(null)}>{t("No day of review")}</button>}
        <button type="button" onClick={onClose}>{t("Cancel")}</button>
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
    </form>
  );
}
