// The documents that a person marked as favorites: the button among the actions of a document,
// and the list at the top of the sidebar. The shell holds the marks, so the list answers the
// button at once.
import { createContext, useContext } from "react";

import { type DocumentEntry, post } from "./api.ts";
import { useAction } from "./hooks.ts";
import { Icon, KindMark } from "./icons.tsx";
import { pageUrl } from "./router.tsx";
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
  if (!list.length) return null;
  return (
    <div className="group favorites">
      <p className="group-name" id="favorites-name">{t("Favorites")}</p>
      <ul aria-labelledby="favorites-name">{list.map(({ path, title, kind }) => (
        <li key={path}><a href={pageUrl(path)} aria-current={path === current ? "page" : undefined}><KindMark kind={kind} /><span>{title}</span></a></li>
      ))}</ul>
    </div>
  );
}
