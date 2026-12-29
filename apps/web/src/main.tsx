import "@fontsource-variable/ibm-plex-sans/wght.css";
import "@fontsource-variable/ibm-plex-sans/wght-italic.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "katex/dist/katex.min.css";
import "./styles.css";
import "./controls.css";
import { I18nProvider } from "react-aria-components";
import { lazy, Suspense, useCallback, useEffect, useMemo, useState } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

import { ApiError, type Change, type DocumentEntry, type Me, type Notice, get, post, query } from "./api.ts";
import { Assistant } from "./assistant.tsx";
import { FeatureSettings } from "./feature-settings.tsx";
import { Administration } from "./administration.tsx";
import { Moves } from "./move.tsx";
import { Sidebar } from "./sidebar.tsx";
import { ChangeScreen, ChangesScreen } from "./changes.tsx";
import { InPlaceDiagrams } from "./diagrams/dialog.tsx";
import { DrawioAddress } from "./diagrams/drawio.tsx";
import { Visiting } from "./diagrams/view.tsx";
import { DocumentScreen } from "./document.tsx";
import { EditScreen } from "./edit.tsx";
import { Favorites } from "./favorites.tsx";
import { GraphScreen } from "./graph.tsx";
import { HistoryScreen } from "./history.tsx";
import { FilesScreen } from "./files.tsx";
import { ahead, forget, setWikiName, taken, useApi } from "./hooks.ts";
import { AccountScreen, SignIn } from "./account.tsx";
import { AccessScreen, NewScreen, SearchScreen, UpkeepScreen } from "./other-screens.tsx";
import { go, LeaveDialog, useLocation } from "./router.tsx";
import { NoticesScreen } from "./notices.tsx";
import { NotesScreen } from "./notes.tsx";
import { StudyScreen, StudyTools } from "./study.tsx";
import { HighlightsScreen } from "./passages.tsx";
import { SettingsScreen } from "./settings.tsx";
import { language, locale, t } from "./words.ts";

const Rooms = lazy(() => import("./rooms.tsx"));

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
    const target = pathname === "/sign-in" ? search.get("notes") ?? "" : pathname;
    const notes = /^\/(?:notes|rooms)(?:\/\d+)?$/.test(target) ? target : null;
    return <SignIn visitor={Boolean(me?.visitor)} onSignedIn={(user, next) => {
      setMe(user);
      setState("in");
      go(next === "/" && notes ? notes : next, { replace: true });
    }} />;
  }
  // Another person sees other documents, so nothing of the one before stays on the screen.
  return <Visiting value={me.visitor}><DrawioAddress value={me.drawio}><Shell key={me.name} me={me} pathname={pathname} search={search} onMe={setMe} /></DrawioAddress></Visiting>;
}

/** The first parts of the addresses that a visitor opens. The others ask to sign in. */
const FOR_VISITORS = new Set(["", "w", "search", "graph", "notes"]);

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
  const changed = useCallback(() => { documents.reload(); waiting.reload(); notices.reload(); marked.reload(); }, [documents.reload, waiting.reload, notices.reload, marked.reload]);
  const moved = () => {
    changed();
    if (me.wiki.menu.length) void get<Me>("/me").then(onMe, () => undefined);
  };
  const list = documents.data ?? [];

  // An agent can propose at any time; returning to the window is when it matters.
  useEffect(() => {
    addEventListener("focus", changed);
    return () => removeEventListener("focus", changed);
  }, [changed]);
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
      case "search": return <SearchScreen words={search.get("q") ?? ""} meaning={me.meaning} />;
      case "recent": return <ChangesScreen key="recent" status={null} />;
      case "review": return <ChangesScreen key="review" status="proposed" />;
      case "changes": return <ChangeScreen key={rest} id={rest} me={me} onChanged={moved} />;
      case "graph": return <GraphScreen center={search.get("around")} />;
      case "admin": return me.can.manage && rest === "features" ? <FeatureSettings onMe={onMe} /> : <Administration manage={me.can.manage} pathname={pathname} />;
      case "upkeep": return <UpkeepScreen />;
      case "files": return <FilesScreen me={me} documents={list} onChanged={changed} />;
      case "account": return <AccountScreen me={me} onMe={onMe} />;
      case "notices": return <NoticesScreen me={me} notices={notices} onMe={onMe} />;
      case "rooms": return <Suspense fallback={<main className="screen">{t("Opening room…")}</main>}><Rooms key={pathname} me={me} route={rest} path={search.get("path")} documents={list} /></Suspense>;
      case "notes": return <NotesScreen key={rest} route={rest} me={me} />;
      case "study": return <StudyScreen id={Number(rest)} />;
      case "highlights": return <HighlightsScreen />;
      case "access": return me.can.manage ? <AccessScreen mcp={me.features.mcp} provider={me.provider} sendsMail={me.sends_mail} /> : <Administration manage={false} pathname={pathname} />;
      case "settings": return me.can.manage ? <SettingsScreen documents={list} onMe={onMe} /> : <Administration manage={false} pathname={pathname} />;
      default: return <main className="screen"><h1>{t("Nothing is at this address")}</h1><p><a href="/">{t("Go to the first page")}</a></p></main>;
    }
  };
  return (
    <Favorites value={favorites}>
      <Moves enabled={me.can.propose && !me.visitor} documents={list} onChanged={moved}>
        <StudyTools documents={list}><div className="shell">
          <Sidebar me={me} pathname={pathname} current={current} words={search.get("q") ?? ""} documents={documents}
            waiting={waiting.data?.length ?? 0} unread={notices.data?.filter((one) => !one.read).length ?? 0} />
          <LeaveDialog />
          <InPlaceDiagrams me={me} documents={list} onChanged={changed}>{screen()}</InPlaceDiagrams>
          {section !== "rooms" && me.features.chat && <Assistant current={list.find((doc) => doc.path === current || doc.path === current + ".md")}
            onChanged={changed} />}
        </div></StudyTools>
      </Moves>
    </Favorites>
  );
}

/** The first part of an address, and the rest as the path it encodes. */
function split(pathname: string): [string, string] {
  const [, section = "", ...rest] = pathname.split("/");
  try {
    return [section, rest.map(decodeURIComponent).join("/")];
  } catch {
    return ["unknown", ""];
  }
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
