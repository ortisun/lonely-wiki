import "@fontsource-variable/ibm-plex-sans/wght.css";
import "@fontsource-variable/ibm-plex-sans/wght-italic.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "katex/dist/katex.min.css";
import "./styles.css";
import "./controls.css";
import { I18nProvider } from "react-aria-components";
import { folderOf } from "@lonely-wiki/core/kinds";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

import { ApiError, type Change, type DocumentEntry, type Me, type Notice, get, post, query, remove } from "./api.ts";
import { Assistant } from "./assistant.tsx";
import { Brand } from "./brand.tsx";
import { ChangeScreen, ChangesScreen } from "./changes.tsx";
import { InPlaceDiagrams } from "./diagrams/dialog.tsx";
import { DrawioAddress } from "./diagrams/drawio.tsx";
import { Visiting } from "./diagrams/view.tsx";
import { DocumentScreen } from "./document.tsx";
import { EditScreen } from "./edit.tsx";
import { FavoriteList, Favorites } from "./favorites.tsx";
import { GraphScreen } from "./graph.tsx";
import { HistoryScreen } from "./history.tsx";
import { FilesScreen } from "./files.tsx";
import { ahead, forget, setWikiName, taken, useApi } from "./hooks.ts";
import { Icon, type IconName, KindMark } from "./icons.tsx";
import { AccountScreen, SignIn } from "./account.tsx";
import { AccessScreen, NewScreen, SearchScreen, UpkeepScreen } from "./other-screens.tsx";
import { go, LeaveDialog, pageUrl, useLocation } from "./router.tsx";
import { useTheme } from "./theme.ts";
import { roleName } from "./kind-names.ts";
import { NoticesScreen } from "./notices.tsx";
import { HighlightsScreen } from "./passages.tsx";
import { SettingsScreen } from "./settings.tsx";
import { language, locale, t } from "./words.ts";

function App() {
  const [me, setMe] = useState<Me | null>(() => taken<Me>("/me"));
  const [state, setState] = useState<"loading" | "out" | "in" | "failed">(me ? "in" : "loading");
  const { pathname, search } = useLocation();
  useEffect(() => {
    // The answer that came before the screens started says the name of the wiki too.
    if (me) return setWikiName(me.wiki.name);
    get<Me>("/me").then((user) => { setWikiName(user.wiki.name); setMe(user); setState("in"); },
      (error: Error) => setState(error instanceof ApiError && error.status === 401 ? "out" : "failed"));
  }, []);
  if (state === "loading") return null;
  if (state === "failed") return <main className="sign-in"><h1>{t("The wiki does not answer")}</h1><p>{t("Check that its server is running.")}</p><button onClick={() => location.reload()}>{t("Try again")}</button></main>;
  const signedOut = state === "out" || !me;
  if (signedOut || pathname === "/sign-in" || (me.visitor && !FOR_VISITORS.has(split(pathname)[0]))) {
    return <SignIn visitor={Boolean(me?.visitor)} onSignedIn={(user, next) => { setMe(user); setState("in"); go(next, { replace: true }); }} />;
  }
  // Another person sees other documents, so nothing of the one before stays on the screen.
  return <Visiting value={me.visitor}><DrawioAddress value={me.drawio}><Shell key={me.name} me={me} pathname={pathname} search={search} onMe={setMe} /></DrawioAddress></Visiting>;
}

/** The first parts of the addresses that a visitor opens. The others ask to sign in. */
const FOR_VISITORS = new Set(["", "w", "search", "graph"]);

function Shell({ me, pathname, search, onMe }: { me: Me; pathname: string; search: URLSearchParams; onMe: (me: Me) => void }) {
  const documents = useApi<DocumentEntry[]>("/documents");
  const waiting = useApi<Change[]>(me.visitor ? null : "/changes?status=proposed");
  const notices = useApi<Notice[]>(me.visitor ? null : "/notices");
  const marked = useApi<number[]>(me.visitor ? null : "/favorites");
  const favorites = useMemo(() => (me.visitor ? null : { ids: new Set(marked.data ?? []), reload: marked.reload }), [me.visitor, marked.data, marked.reload]);
  // The tab carries the name that the owner gave the wiki.
  useEffect(() => setWikiName(me.wiki.name), [me.wiki.name]);
  // The messages of the wiki come in the language of the screens of the person.
  useEffect(() => {
    if (!me.visitor && me.language !== language) void post("/account/language", { language }).catch(() => undefined);
  }, [me.visitor, me.language]);
  const [open, setOpen] = useState(false);
  const [theme, toggleTheme] = useTheme();
  const menu = useRef<HTMLButtonElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const words = pathname === "/search" ? (search.get("q") ?? "") : "";
  const changed = useCallback(() => { documents.reload(); waiting.reload(); notices.reload(); marked.reload(); }, [documents.reload, waiting.reload, notices.reload, marked.reload]);
  const list = documents.data ?? [];

  // On a phone the first keystroke changes the route. Keep the field visible until Search is pressed.
  useEffect(() => { if (pathname !== "/search") setOpen(false); }, [pathname]);
  // An agent can propose at any time; returning to the window is when it matters.
  useEffect(() => {
    addEventListener("focus", changed);
    return () => removeEventListener("focus", changed);
  }, [changed]);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key === "k") {
        event.preventDefault();
        setOpen(true);
        requestAnimationFrame(() => field.current?.select());
      }
      if (event.key === "Escape") { setOpen(false); menu.current?.focus({ preventScroll: true }); }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);

  const [section = "", rest = ""] = split(pathname);
  const home = list.find((one) => one.path.toLowerCase() === "home.md")?.path;
  /** The document on the screen, for the places of the sidebar that lead to it. */
  const current = section === "w" || section === "edit" || section === "history" ? rest : section === "" ? (home ?? "") : "";
  const screen = () => {
    switch (section) {
      case "": return documents.data === null && !documents.error ? null : home ? <DocumentScreen key={home} path={home} me={me} onChanged={changed} /> : me.visitor ? <main className="screen"><h1>{t("Welcome")}</h1><p>{t("This wiki has no first page yet. Its documents are in the list.")}</p></main> : <ChangesScreen status={null} />;
      case "w": return <DocumentScreen key={rest} path={rest} me={me} onChanged={changed} />;
      case "edit": return <EditScreen key={rest} path={rest} from={search.get("from")} me={me} documents={list} onChanged={changed} />;
      case "history": return <HistoryScreen key={rest} path={rest} me={me} onChanged={changed} />;
      case "new": return <NewScreen key={search.get("path") ?? ""} suggested={search.get("path") ?? ""} documents={list} />;
      case "search": return <SearchScreen words={words} meaning={me.meaning} />;
      case "recent": return <ChangesScreen key="recent" status={null} />;
      case "review": return <ChangesScreen key="review" status="proposed" />;
      case "changes": return <ChangeScreen key={rest} id={rest} me={me} onChanged={changed} />;
      case "graph": return <GraphScreen center={search.get("around")} />;
      case "upkeep": return <UpkeepScreen />;
      case "files": return <FilesScreen me={me} documents={list} onChanged={changed} />;
      case "account": return <AccountScreen me={me} onMe={onMe} />;
      case "notices": return <NoticesScreen me={me} notices={notices} onMe={onMe} />;
      case "highlights": return <HighlightsScreen />;
      case "access": return <AccessScreen provider={me.provider} sendsMail={me.sends_mail} />;
      case "settings": return <SettingsScreen documents={list} onMe={onMe} />;
      default: return <main className="screen"><h1>{t("Nothing is at this address")}</h1><p><a href="/">{t("Go to the first page")}</a></p></main>;
    }
  };
  const link = (to: string, label: string, icon: IconName, count?: number, counted = t("{count} waiting", { count: count ?? 0 })) => (
    <a href={to} aria-current={pathname === to ? "page" : undefined}><Icon name={icon} /><span>{label}</span>{count ? <strong className="count" aria-label={counted}>{count}</strong> : null}</a>
  );
  const unread = notices.data?.filter((one) => !one.read).length ?? 0;
  return (
    <Favorites value={favorites}><div className={`shell ${open ? "menu-open" : ""}`}>
      <button ref={menu} className="menu-button" aria-expanded={open} aria-controls="sidebar" onClick={() => setOpen(!open)}><Icon name={open ? "close" : "menu"} />{open ? t("Close") : t("Menu")}</button>
      <nav id="sidebar" aria-label={t("Wiki")}>
        <a className="brand" href="/"><Brand name={me.wiki.name} logo={me.wiki.logo} /></a>
        <div className="search">
          <Icon name="search" />
          <input ref={field} type="search" aria-label={t("Search the wiki")} placeholder={t("Search")} value={words} autoFocus={pathname === "/search"} enterKeyHint="search"
            onKeyDown={(event) => { if (event.key === "Enter" && !event.nativeEvent.isComposing) setOpen(false); }}
            onChange={(event) => go(`/search?q=${encodeURIComponent(event.target.value)}`, { replace: pathname === "/search" })} />
          <kbd aria-hidden="true">{SHORTCUT}</kbd>
        </div>
        <div className="group">
          {!me.visitor && link("/recent", t("Recent changes"), "recent")}
          {!me.visitor && link("/review", t("Review"), "review", waiting.data?.length)}
          {!me.visitor && link("/notices", t("Notices"), "bell", unread, t("{count} not read", { count: unread }))}
          {!me.visitor && link("/highlights", t("Notebook"), "highlight")}
          {link("/graph", t("Graph"), "graph")}
          {me.can.propose && !me.visitor && <Assistant current={list.find((doc) => doc.path === current || doc.path === current + ".md")}
            onNavigate={() => setOpen(false)} onChanged={changed} />}
        </div>
        {/* What is the wiki's own scrolls as one: the menu of the owner, the favorites of the person, the documents. */}
        <div className="sidebar-own">
          {me.wiki.menu.length > 0 && (
            <div className="group own-menu" role="group" aria-label={t("Links of this wiki")}>
              {me.wiki.menu.map((one, index) => ("url" in one
                // The server keeps only an address over HTTPS, and the screen checks it again.
                ? one.url.startsWith("https://") && <a key={index} href={one.url} target="_blank" rel="noreferrer noopener"><Icon name="open" /><span>{one.label}</span><span className="hidden">{t("(opens in a new tab)")}</span></a>
                : <a key={index} href={pageUrl(one.path)} aria-current={one.path === current ? "page" : undefined}><KindMark kind={one.kind} /><span>{one.label}</span></a>))}
            </div>
          )}
          <FavoriteList documents={list} current={current} />
          <div className="group tree">
            <p className="group-name">{t("Documents")} {me.can.propose && <a className="add" href="/new"><Icon name="plus" size={14} />{t("New")}</a>}</p>
            {documents.error && <p className="problem">{documents.error.message}</p>}
            {documents.data && <Tree documents={list} current={current} />}
          </div>
        </div>
        {!me.visitor && (
          <div className="group">
            <p className="group-name">{t("Manage")}</p>
            {link("/upkeep", t("Upkeep"), "upkeep")}
            {link("/files", t("Import and export"), "files")}
            {me.can.manage && link("/access", t("Access"), "access")}
            {me.can.manage && link("/settings", t("Settings"), "settings")}
          </div>
        )}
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
      <LeaveDialog />
      <InPlaceDiagrams me={me} documents={list} onChanged={changed}>{screen()}</InPlaceDiagrams>
    </div></Favorites>
  );
}

/** The keys that open the search, as this machine names them. */
const SHORTCUT = /Mac|iPhone|iPad/.test(navigator.platform) ? "\u2318K" : "Ctrl K";

/** The first part of an address, and the rest as the path it encodes. */
function split(pathname: string): [string, string] {
  const [, section = "", ...rest] = pathname.split("/");
  try {
    return [section, rest.map(decodeURIComponent).join("/")];
  } catch {
    return ["unknown", ""];
  }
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
  return (
    <ul>
      {[...folder.folders.values()].map((child) => (
        <li key={child.path}><details open={current.startsWith(`${child.path}/`) || !current.includes("/")}><summary><Icon name="chevron" size={12} />{child.name}</summary><Branch folder={child} current={current} /></details></li>
      ))}
      {folder.documents.map(({ path, title, kind }) => (
        <li key={path}><a href={pageUrl(path)} aria-current={path === current ? "page" : undefined}><KindMark kind={kind} /><span>{title}</span></a></li>
      ))}
    </ul>
  );
}

/**
 * Start the screens. A public wiki sends a document already drawn, for whoever runs no script.
 * That drawing stays on the screen until the screens have what they need to draw the same
 * document whole, and they take its place in one step: nothing blinks and nothing moves.
 */
async function start(): Promise<void> {
  const place = document.getElementById("app") as HTMLElement;
  const drawn = place.querySelector<HTMLElement>("[data-prepared]");
  if (!drawn) {
    createRoot(place).render(<I18nProvider locale={locale}><App /></I18nProvider>);
    return;
  }
  const [section, rest] = split(location.pathname);
  // The same questions that the first screen asks: who reads, the list, and the document.
  const reached = await ahead("/me", "/documents", query("/document", { path: section === "w" ? rest : drawn.dataset.prepared ?? "" }));
  // A wiki that does not answer leaves the text that came with the page, which is still read.
  if (!reached) return;
  flushSync(() => createRoot(place).render(<I18nProvider locale={locale}><App /></I18nProvider>));
  forget();
}

void start();
