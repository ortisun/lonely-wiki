import "./sidebar.css";
import { folderOf } from "@wiki-pp/core/kinds";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { AdminNav } from "./administration.tsx";
import { type DocumentEntry, type Me, remove } from "./api.ts";
import { Brand } from "./brand.tsx";
import { FavoriteList } from "./favorites.tsx";
import type { Loaded } from "./hooks.ts";
import { Icon, type IconName, KindMark } from "./icons.tsx";
import { roleName } from "./kind-names.ts";
import { DocumentRow, useDropFolder } from "./move.tsx";
import { go, pageUrl } from "./router.tsx";
import { useTheme } from "./theme.ts";
import { t } from "./words.ts";

const shortcut = /Mac|iPhone|iPad/.test(navigator.platform) ? "\u2318K" : "Ctrl K";
const narrow = matchMedia("(max-width: 760px)");
function listen(update: () => void) {
  narrow.addEventListener("change", update);
  return () => narrow.removeEventListener("change", update);
}

interface Navigation {
  me: Me;
  pathname: string;
  current: string;
  words: string;
  documents: Loaded<DocumentEntry[]>;
  waiting: number;
  unread: number;
}

export function Sidebar({ me, pathname, current, words, documents, waiting, unread }: Navigation) {
  const [theme, toggleTheme] = useTheme();
  const phone = useSyncExternalStore(listen, () => narrow.matches);
  const drawer = useRef<HTMLDialogElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const [expanded, expand] = useState(false);
  const tools = useRef<HTMLButtonElement>(null);
  const administration = ["/admin", "/admin/features", "/access", "/settings", "/files", "/upkeep"].includes(pathname);
  const list = documents.data ?? [];
  const root = useDropFolder("");
  const close = () => { expand(false); drawer.current?.close(); };
  const show = () => { if (drawer.current && !drawer.current.open) drawer.current.showModal(); };
  useEffect(() => {
    if (pathname !== "/search") close();
  }, [pathname]);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k" && !document.querySelector("dialog[open]:not(.nav-drawer), .overlay")) {
        event.preventDefault();
        show();
        field.current?.select();
      }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);

  const link = (to: string, label: string, icon: IconName, count = 0, counted = t("{count} waiting", { count })) => (
    <a href={to} aria-current={pathname === to ? "page" : undefined}><Icon name={icon} /><span>{label}</span>
      {count > 0 && <strong className="count" aria-label={counted}>{count}</strong>}</a>
  );
  const nav = (
    <nav id="sidebar" aria-label={t("Wiki")} onClick={(event) => {
      if ((event.target as Element).closest("a[href]") && !event.metaKey && !event.ctrlKey) close();
    }} onKeyDown={(event) => {
      if (event.key === "Escape" && expanded) {
        event.preventDefault();
        expand(false);
        tools.current?.focus();
      }
    }}>
      <div className="nav-head">
        <a className="brand" href="/"><Brand name={me.wiki.name} logo={me.wiki.logo} /></a>
        {phone && <button type="button" className="icon-button" aria-label={t("Close")} onClick={close}><Icon name="close" size={19} /></button>}
      </div>
      <div className="search">
        <Icon name="search" />
        <input ref={field} type="search" aria-label={t("Search the wiki")} placeholder={t("Search")} value={pathname === "/search" ? words : ""}
          autoFocus={!phone && pathname === "/search"} enterKeyHint="search"
          onKeyDown={(event) => { if (event.key === "Enter" && !event.nativeEvent.isComposing) { event.preventDefault(); close(); } }}
          onChange={(event) => go(`/search?q=${encodeURIComponent(event.target.value)}`, { replace: pathname === "/search" })} />
        <kbd aria-hidden="true">{shortcut}</kbd>
      </div>
      {administration ? <AdminNav manage={me.can.manage} pathname={pathname} /> : <>
        <div className="sidebar-own">
          <a className="notes-shortcut" href="/notes" aria-current={pathname === "/notes" || pathname.startsWith("/notes/") ? "page" : undefined}>
            <Icon name="note" size={18} />{me.visitor ? t("Public notes") : t("My notes")}
          </a>
          <FavoriteList documents={list} current={current} />
          <section className="group tree" aria-labelledby="tree-name">
            <div className="group-name" {...root}>
              <h2 id="tree-name"><Icon name="library" size={17} />{root["data-dragging"] ? t("Top folder") : t("Documents")}</h2>
              {me.can.propose && !root["data-dragging"] && <a className="add" href="/new"><Icon name="plus" size={14} />{t("New")}</a>}
            </div>
            {documents.error && <p className="problem">{documents.error.message}</p>}
            {documents.data && <Tree documents={list} current={current} />}
          </section>
        </div>
        <div className="group nav-actions">
          {me.visitor && !me.wiki.menu.length ? link("/graph", t("Graph"), "graph") : <>
            <button className="nav-toggle" type="button" ref={tools} aria-expanded={expanded} aria-controls="wiki-shortcuts"
              data-active={["/recent", "/review", "/notices", "/highlights", "/study", "/graph"].includes(pathname) || pathname.startsWith("/study/")} onClick={() => expand(!expanded)}>
              <Icon name="shortcuts" />{t("Shortcuts")}
              {!expanded && unread + waiting > 0 && <strong className="count" aria-label={t("{reviews} to review, {notices} unread", { reviews: waiting, notices: unread })}>{unread + waiting}</strong>}
              <Icon name="chevron" size={14} />
            </button>
            <div id="wiki-shortcuts" hidden={!expanded}>
              {me.wiki.menu.length > 0 && (
                <div className="own-menu" role="group" aria-label={t("Links of this wiki")}>
                  {me.wiki.menu.map((one, index) => ("url" in one
                    ? one.url.startsWith("https://") && <a key={index} href={one.url} target="_blank" rel="noreferrer noopener"><Icon name="open" /><span>{one.label}</span><span className="hidden">{t("(opens in a new tab)")}</span></a>
                    : <a key={index} href={pageUrl(one.path)} aria-current={one.path === current ? "page" : undefined}><KindMark kind={one.kind} /><span>{one.label}</span></a>))}
                </div>
              )}
              {!me.visitor && link("/rooms", t("My rooms"), "comment")}
              {!me.visitor && link("/recent", t("Recent changes"), "recent")}
              {!me.visitor && link("/review", t("Review"), "review", waiting)}
              {!me.visitor && link("/notices", t("Notices"), "bell", unread, t("{count} not read", { count: unread }))}
              {!me.visitor && link("/study", t("Study"), "study")}
              {!me.visitor && link("/highlights", t("Notebook"), "highlight")}
              {link("/graph", t("Graph"), "graph")}
            </div>
          </>}
          {!me.visitor && <a href="/admin"><Icon name="admin" />{t("Administration")}<Icon name="chevron" size={14} /></a>}
        </div>
      </>}
      <div className="foot">
        {me.visitor ? <a className="who" href="/sign-in"><span className="avatar"><Icon name="enter" /></span><span className="who-name">{t("Sign in")}</span></a> : (
          <a className="who" href="/account" aria-current={pathname === "/account" ? "page" : undefined} title={t("Your account")}>
            <span className="avatar" aria-hidden="true">{me.name.slice(0, 1).toUpperCase()}</span>
            <span className="who-name">{me.name}<small>{roleName(me.role)}</small></span>
          </a>
        )}
        <button className="icon-button" onClick={toggleTheme} aria-label={theme === "dark" ? t("Light theme") : t("Dark theme")} title={theme === "dark" ? t("Light theme") : t("Dark theme")}><Icon name={theme === "dark" ? "sun" : "moon"} /></button>
        {!me.visitor && <button className="icon-button" aria-label={t("Sign out {name}", { name: me.name })} title={t("Sign out")} onClick={() => void remove("/session").then(() => location.assign("/"))}><Icon name="leave" /></button>}
      </div>
    </nav>
  );
  return <>
    <button className="skip-nav" onClick={() => {
      const main = document.querySelector("main");
      if (main) { main.tabIndex = -1; main.focus(); }
    }}>{t("Skip to content")}</button>
    {phone ? <>
      <button className="menu-button" aria-controls="sidebar" aria-haspopup="dialog" onClick={show}><Icon name="menu" />{t("Menu")}</button>
      <dialog className="nav-drawer" ref={drawer} aria-label={t("Menu")} onClose={() => expand(false)}
        onClick={(e) => { if (e.target === drawer.current) close(); }}>{nav}</dialog>
    </> : nav}
  </>;
}

interface Folder { name: string; path: string; folders: Map<string, Folder>; documents: DocumentEntry[] }

function Tree({ documents, current }: { documents: readonly DocumentEntry[]; current: string }) {
  const root = useMemo(() => {
    const top: Folder = { name: "", path: "", folders: new Map(), documents: [] };
    for (const document of documents) {
      let folder = top;
      for (const name of folderOf(document.path).split("/").filter(Boolean)) {
        const path = folder.path ? `${folder.path}/${name}` : name;
        const next: Folder = folder.folders.get(name) ?? { name, path, folders: new Map(), documents: [] };
        folder.folders.set(name, next);
        folder = next;
      }
      folder.documents.push(document);
    }
    return top;
  }, [documents]);
  if (!documents.length) return <p className="quiet">{t("No documents yet.")}</p>;
  return <Branch folder={root} current={current} />;
}

function Branch({ folder, current }: { folder: Folder; current: string }) {
  return <ul>
    {folder.documents.map((doc) => <li key={doc.id}><DocumentRow doc={doc} current={current} /></li>)}
    {[...folder.folders.values()].map((child) => <li key={child.path}><FolderBranch folder={child} current={current} /></li>)}
  </ul>;
}

function FolderBranch({ folder, current }: { folder: Folder; current: string }) {
  const drop = useDropFolder(folder.path);
  return <details open={current.startsWith(`${folder.path}/`) || !current.includes("/")}>
    <summary {...drop}><Icon name="chevron" size={12} /><Icon name="folder" /><span>{folder.name}</span></summary>
    <Branch folder={folder} current={current} />
  </details>;
}
