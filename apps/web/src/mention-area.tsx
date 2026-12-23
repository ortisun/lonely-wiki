// The field where a comment is written. After an `@` it offers the names of the people of the
// wiki, since a name has to be written whole for the person to be told.
import { type KeyboardEvent, type TextareaHTMLAttributes, useEffect, useId, useRef, useState } from "react";

import { get } from "./api.ts";
import { t } from "./words.ts";

let asked: Promise<string[]> | null = null;

/** The names of the people of the wiki, asked once for the whole visit. */
function usePeople(): readonly string[] {
  const [people, setPeople] = useState<readonly string[]>([]);
  useEffect(() => {
    let current = true;
    asked ??= get<string[]>("/people").catch(() => {
      asked = null;
      return [];
    });
    void asked.then((names) => current && setPeople(names));
    return () => {
      current = false;
    };
  }, []);
  return people;
}

/** The `@` that is being written before the cursor, and the letters after it. */
function writing(text: string, cursor: number): { at: number; typed: string } | null {
  const at = text.lastIndexOf("@", cursor - 1);
  if (at === -1 || (at > 0 && /[\p{L}\p{N}._@-]/u.test(text[at - 1] ?? ""))) return null;
  const typed = text.slice(at + 1, cursor);
  return typed.length <= 40 && !typed.includes("\n") ? { at, typed } : null;
}

type Props = Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "value" | "onChange"> & { value: string; onChange: (value: string) => void };

export function MentionArea({ value, onChange, onKeyDown, ...rest }: Props) {
  const people = usePeople();
  const field = useRef<HTMLTextAreaElement>(null);
  const list = useId();
  const [cursor, setCursor] = useState(0);
  const [active, setActive] = useState(0);
  // The `@` that the person closed with Escape, so that the names do not come back at once.
  const [closed, setClosed] = useState(-1);
  const now = writing(value, cursor);
  const low = now?.typed.toLowerCase() ?? "";
  const names = now && now.at !== closed ? people.filter((name) => name.toLowerCase().startsWith(low) && name.toLowerCase() !== low).slice(0, 6) : [];
  const chosen = Math.min(active, names.length - 1);
  const pick = (name: string) => {
    if (!now) return;
    const next = `${value.slice(0, now.at)}@${name} ${value.slice(cursor)}`;
    const end = now.at + name.length + 2;
    onChange(next);
    setCursor(end);
    // After React writes the new text, or the cursor would go to its end.
    requestAnimationFrame(() => field.current?.setSelectionRange(end, end));
  };
  const keys = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (names.length) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        setActive((chosen + (event.key === "ArrowDown" ? 1 : names.length - 1)) % names.length);
        return;
      }
      if ((event.key === "Enter" && !event.metaKey && !event.ctrlKey) || event.key === "Tab") {
        event.preventDefault();
        pick(names[chosen] ?? "");
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setClosed(now?.at ?? -1);
        return;
      }
    }
    onKeyDown?.(event);
  };
  return (
    <span className="mention-area">
      <textarea {...rest} ref={field} value={value} aria-autocomplete="list" aria-controls={names.length ? list : undefined}
        aria-activedescendant={names.length ? `${list}-${chosen}` : undefined} onKeyDown={keys}
        onChange={(event) => { onChange(event.target.value); setCursor(event.target.selectionStart); setActive(0); }}
        onSelect={(event) => setCursor(event.currentTarget.selectionStart)} />
      {names.length > 0 && (
        <ul id={list} role="listbox" aria-label={t("People to mention")}>
          {names.map((name, index) => (
            // The mouse must not take the cursor out of the text.
            <li key={name} id={`${list}-${index}`} role="option" aria-selected={index === chosen} onMouseDown={(event) => { event.preventDefault(); pick(name); }}>{name}</li>
          ))}
        </ul>
      )}
    </span>
  );
}
