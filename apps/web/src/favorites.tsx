// The documents that a person marked as favorites: the button among the actions of a document,
// and the list at the top of the sidebar. The shell holds the marks, so the list answers the
// button at once.
import { createContext, useContext, useState } from "react";

import { type DocumentEntry, post } from "./api.ts";
import { useAction } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { DocumentRow } from "./move.tsx";
import { locale, t } from "./words.ts";

/** The numbers of the favorite documents of whoever is signed in. Null for a visitor, who has none. */
export const Favorites = createContext<{ ids: ReadonlySet<number>; reload: () => void } | null>(null);

/** On a document: a star that is solid when the document is a favorite, and pressed for a screen reader. */
export function FavoriteButton({ id, path }: { id: number; path: string }) {
  const favorites = useContext(Favorites);
  // The button is never turned off while it saves, or the focus of whoever uses the keyboard would be lost.
  const { run } = useAction();
  if (!favorites) return null;
  const on = favorites.ids.has(id);
  return (
    <button className="quiet-button" aria-pressed={on} title={on ? t("Take this document out of your favorites") : t("Keep this document at the top of your sidebar")}
      onClick={() => void run(async () => { await post("/favorite", { path, on: !on }); favorites.reload(); })}>
      <Icon name="star" filled={on} />{t("Favorite")}
    </button>
  );
}

/**
 * The favorites of the person, in the order of their titles. The list is made of the documents
 * the person reads now, so a deleted one and one in a folder that was closed drop out.
 */
export function FavoriteList({ documents, current }: { documents: readonly DocumentEntry[]; current: string }) {
  const favorites = useContext(Favorites);
  const list = documents.filter((one) => favorites?.ids.has(one.id)).sort((a, b) => a.title.localeCompare(b.title, locale, { sensitivity: "base", numeric: true }));
  const [all, showAll] = useState(false);
  if (!favorites) return null;
  return <section className="group favorites" aria-labelledby="favorites-name">
    <div className="group-name">
      <h2 id="favorites-name"><Icon name="star" filled size={17} />{t("Favorites")}</h2>
      {list.length > 0 && <span className="favorite-total">{list.length}</span>}
    </div>
    {list.length ? <ul id="favorite-list">{(all ? list : list.slice(0, 5)).map((doc) => (
      <li key={doc.id}><DocumentRow doc={doc} current={current} /></li>
    ))}</ul> : <p className="quiet">{t("Star a document to keep it here.")}</p>}
    {list.length > 5 && <button className="quiet-button" aria-controls="favorite-list" aria-expanded={all}
      onClick={() => showAll(!all)}>{all ? t("Show fewer favorites") : t("All {count} favorites", { count: list.length })}</button>}
  </section>;
}
