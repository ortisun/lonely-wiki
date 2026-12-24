// What the editor knows of a session in which several people write one text, and the hook that
// opens one. The session itself (`together.ts`) carries Yjs and is loaded with the editor.
import { useEffect, useState } from "react";

import type { Session } from "./together.ts";

/**
 * `opening` until the text arrived. `together` while the connection carries it. `away` while a
 * connection that dropped is tried again. `alone` when no session opened, so the person writes
 * as without sessions. `ended` when the session went on without this browser, which keeps its text.
 */
/**
 * The colors that tell the cursors apart, by the number the wiki gives each connection. Each has
 * a contrast of 4.5 to 1 with white, for the name on a cursor and for a cursor on the light page,
 * and of 3 to 1 with the dark page, where a cursor is a line and not a text.
 */
export const COLORS = ["#d4303a", "#1f6feb", "#218739", "#8957e5", "#c2540a", "#0b7f99"];

export type Stage = "opening" | "together" | "away" | "alone" | "ended";
export interface Person { name: string; color: number }
/** What someone else did to the document while this person writes. */
export interface News { what: "published" | "proposed" | "outside"; by: string; at: number }

export interface Shared {
  stage: Stage;
  /** The revision whose text the session started from. */
  seed: number | null;
  /** The revision that the text goes on from. */
  base: number | null;
  /** Every connection of the session, this one too. */
  people: Person[];
  me: Person | null;
  news: News | null;
  /** Why the person writes alone or the session ended: `full`, `access`, `left`, `slow`, `closed`. */
  why: string;
  session: Session | null;
}

const none = (stage: Stage): Shared => ({ stage, seed: null, base: null, people: [], me: null, news: null, why: "", session: null });

/** Open the session of a document while its editor is open. With `on` false the person writes alone. */
export function useTogether(path: string, on: boolean): Shared {
  const [shared, setShared] = useState<Shared>(() => none(on ? "opening" : "alone"));
  useEffect(() => {
    if (!on) return undefined;
    let session: Session | null = null;
    let left = false;
    import("./together.ts").then(({ join }) => {
      if (left) return;
      session = join(path, (now) => setShared({ ...now, session }));
    }, () => setShared(none("alone")));
    return () => {
      left = true;
      session?.leave();
    };
  }, [path, on]);
  return shared;
}

/** The other people of a session, each once, whatever the number of windows they have open. */
export function others(shared: Shared): Person[] {
  const seen = new Set<string>(shared.me ? [shared.me.name] : []);
  return shared.people.filter(({ name }) => !seen.has(name) && seen.add(name));
}
