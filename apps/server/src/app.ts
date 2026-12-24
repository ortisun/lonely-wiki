import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { FILE_TYPES, IMAGE_TYPES, extensionOf } from "@lonely-wiki/core";
import { Hono } from "hono";
import { bodyLimit } from "hono/body-limit";
import { deleteCookie, getCookie, setCookie } from "hono/cookie";
import { z } from "zod";

import { Comments, mayComment } from "./comments.ts";
import { Highlights } from "./highlights.ts";
import { Reads } from "./reads.ts";
import { markMentions } from "./mentions.ts";
import { WikiError } from "./errors.ts";
import { Favorites } from "./favorites.ts";
import { zipOf } from "./files.ts";
import type { Mail } from "./mail.ts";
import { renderPage } from "./markdown.ts";
import { handleMcp } from "./mcp.ts";
import type { Meaning } from "./meaning.ts";
import type { Sources } from "./sources.ts";
import type { Mirror } from "./mirror.ts";
import { Notices } from "./notices.ts";
import type { Oidc } from "./oidc.ts";
import { type Principal, type Principals, ROLES, SESSION_COOKIE, VISITOR, atLeast, requireRole } from "./principals.ts";
import { Public, languageOf } from "./public.ts";
import { Settings } from "./settings.ts";
import type { Together } from "./together.ts";
import { View } from "./view.ts";
import { EVENTS, Webhooks } from "./webhooks.ts";
import { type EditInput, type Wiki, mayPublish } from "./wiki.ts";

const COOKIE = SESSION_COOKIE;
/** The ticket between the password and the code of the second factor. It goes only to the address that takes the code. */
const TICKET = "lonely_wiki_code";
const COMING_BACK = "lonely_wiki_sign_in";
const REFUSED = "lonely_wiki_refused";
/** What a visitor of a public wiki may ask for. Anything else answers as it does to a stranger. */
const FOR_VISITORS = /^\/(?:api\/(?:me|documents|document|search|graph|story)|render\/[^/]+|raw\/[^/]+)$/;
const TYPES: Readonly<Record<string, string>> = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml", ".woff2": "font/woff2", ".woff": "font/woff", ".ttf": "font/ttf", ".json": "application/json", ".png": "image/png",
};

const editSchema = z.object({
  action: z.enum(["write", "delete"]), path: z.string(), new_path: z.string().optional(),
  content: z.string().optional(), base_revision: z.number().int().nullable().optional(),
});
const changeSchema = z.object({ message: z.string(), edits: z.array(editSchema), publish: z.boolean() });

export interface AppOptions {
  wiki: Wiki;
  principals: Principals;
  /** The built screens. */
  web: string;
  /** The sessions in which several people write one text. Without it, each person writes alone. */
  together?: Together | undefined;
  /** The address of the draw.io that this installation runs, if any. */
  drawio?: string | undefined;
  mirror?: Mirror | undefined;
  meaning?: Meaning | undefined;
  oidc?: Oidc | undefined;
  /** The sender of email, when the installation named a server for it. */
  mail?: Mail | undefined;
  /** The address of the wiki as a browser opens it, for the links of a message to another program. */
  address?: string | undefined;
  /** How many people make a passage one that everyone sees underlined. Three when absent. */
  popular?: number | undefined;
  /** What asks an index of papers, when the installation turned it on. */
  sources?: Sources | undefined;
}

export function createApp({ wiki, principals, web, drawio, mirror, meaning, oidc, mail, address, popular, together, sources }: AppOptions) {
  const highlights = new Highlights(wiki.db, popular);
  const reads = new Reads(wiki.db);
  const hooks = new Webhooks(wiki.db, { address: address ?? "" });
  const comments = new Comments(wiki.db);
  const notices = new Notices(wiki.db);
  const settings = new Settings(wiki.db);
  const favorites = new Favorites(wiki.db);
  /** The wiki as a visitor sees it, which is how the name and the logo are public: no closed folder. */
  const open = async () => new View(wiki, VISITOR, await principals.hidden(VISITOR));
  // Whoever follows a document is told at once, and the email gathers what was told.
  wiki.onChange = async (id, what) => {
    await notices.changed(id, what);
    void mail?.sync();
    void hooks.changed(id, what).catch((error: unknown) => console.error("A webhook was not told:", error));
    void together?.changed(id, what).catch((error: unknown) => console.error("A session was not told:", error));
  };
  comments.onAdded = async (id) => {
    await notices.commented(id);
    void mail?.sync();
    void hooks.commented(id).catch((error: unknown) => console.error("A webhook was not told:", error));
  };
  const app = new Hono<{ Variables: { user: Principal; view: View } }>();
  const drawioOrigin = drawio ? new URL(drawio).origin : "";
  // Only this server, and the draw.io of the installation in a frame: opening a page never
  // tells another site that someone read it.
  const policy = [
    "default-src 'self'", "script-src 'self' 'wasm-unsafe-eval'", "style-src 'self' 'unsafe-inline'", "img-src 'self' data: blob:",
    "font-src 'self' data:", "connect-src 'self' data: blob:", "worker-src 'self' blob:", `frame-src 'self' ${drawioOrigin}`.trim(),
    "object-src 'none'", "base-uri 'none'", "form-action 'self'", "frame-ancestors 'none'",
  ].join("; ");

  app.onError((error, c) => {
    if (error instanceof WikiError) return c.json({ error: error.message, details: error.details }, error.status);
    if (error instanceof z.ZodError) return c.json({ error: `The request is not valid: ${error.issues[0]?.message ?? ""}` }, 400);
    if (error instanceof SyntaxError) return c.json({ error: "The request is not JSON." }, 400);
    console.error(error);
    return c.json({ error: "The wiki failed to answer. The error is in its log." }, 500);
  });
  app.use(async (c, next) => {
    await next();
    c.header("X-Content-Type-Options", "nosniff");
    c.header("Referrer-Policy", "same-origin");
    if (!c.res.headers.has("Content-Security-Policy")) c.header("Content-Security-Policy", policy);
  });
  app.use(bodyLimit({ maxSize: 24 * 1024 * 1024, onError: (c) => c.json({ error: "The request is larger than 24 MiB." }, 400) }));

  // For whatever watches the server: it answers only when the database does.
  app.get("/health", async (c) => {
    await wiki.db.query("select 1");
    return c.text("ok");
  });

  app.all("/mcp", async (c) => {
    const token = /^Bearer (.+)$/i.exec(c.req.header("authorization") ?? "")?.[1];
    const agent = token ? await principals.byToken(token) : null;
    if (!agent) return c.json({ error: "Send the token of an agent as `Authorization: Bearer <token>`." }, 401);
    return handleMcp(c.req.raw, new View(wiki, agent, await principals.hidden(agent)), { principals, comments, highlights, settings, meaning });
  });

  // The cookie authorizes the screens, so a request that writes must come from them.
  app.use("/api/*", async (c, next) => {
    if (c.req.method !== "GET") {
      const origin = c.req.header("origin");
      const site = c.req.header("sec-fetch-site");
      const json = c.req.header("content-type")?.startsWith("application/json");
      if (!json || (site && site !== "same-origin") || (origin && new URL(origin).host !== c.req.header("host"))) {
        throw new WikiError(403, "The request does not come from the wiki.");
      }
    }
    await next();
  });

  app.post("/api/session", async (c) => {
    const input = z.union([z.object({ token: z.string() }), z.object({ email: z.string().max(254), password: z.string().max(1000) })]).parse(await c.req.json());
    let token = "token" in input ? input.token.trim() : "";
    let user = token ? await principals.byToken(token) : null;
    if (!user) {
      // A password, or an address that came by email for someone who forgot it, which works once.
      const entry = "token" in input ? await principals.useReset(token) : await principals.signInWithPassword(input);
      if (entry && "ticket" in entry) {
        // Someone with a second factor has no session yet: the browser holds a ticket for the code.
        setCookie(c, TICKET, entry.ticket, { httpOnly: true, sameSite: "Strict", path: "/api/session", maxAge: 5 * 60, secure: overHttps(c.req) });
        return c.json({ second_factor: true }, 202);
      }
      if (entry) [token, user] = [entry.session, await principals.byToken(entry.session)];
    }
    if (!user || user.kind !== "person") throw new WikiError(401, "This is not the token of a person with access.");
    const days = "token" in input ? 90 : 30;
    setCookie(c, COOKIE, token, { httpOnly: true, sameSite: "Strict", path: "/", maxAge: 60 * 60 * 24 * days, secure: overHttps(c.req) });
    return c.json(user);
  });
  // The second step, for someone with a second factor: the code of the app, or a recovery code.
  app.post("/api/session/code", async (c) => {
    const { code } = z.object({ code: z.string().max(100) }).parse(await c.req.json());
    const token = await principals.signInWithCode(getCookie(c, TICKET) ?? "", code);
    deleteCookie(c, TICKET, { path: "/api/session" });
    setCookie(c, COOKIE, token, { httpOnly: true, sameSite: "Strict", path: "/", maxAge: 60 * 60 * 24 * 30, secure: overHttps(c.req) });
    return c.json(await principals.byToken(token));
  });
  // Why the last sign-in failed comes in a cookie, so that no link can put words on the screen.
  // The sign-in page also shows whose wiki this is: its name and its logo, and nothing else of it.
  app.get("/api/sign-in", async (c) => {
    const refused = getCookie(c, REFUSED) ?? "";
    if (refused) deleteCookie(c, REFUSED, { path: "/api/sign-in" });
    return c.json({ provider: Boolean(oidc), mail: Boolean(mail), refused, ...(await settings.brand(await open())) });
  });
  // The logo, for anyone: the sign-in page shows it before a session exists. The address names
  // no document, so it gives this one image and never another.
  app.get("/logo", async (c) => {
    const logo = await settings.logo(await open());
    if (!logo) throw new WikiError(404, "This wiki has no logo.");
    const tag = `"${logo.revision}"`;
    const headers = { ETag: tag, "Cache-Control": "no-cache" };
    if (c.req.header("if-none-match") === tag) return c.body(null, 304, headers);
    return c.body(new Uint8Array(logo.bytes), 200, {
      ...headers, "Content-Type": logo.type, "Content-Security-Policy": "default-src 'none'; sandbox", "X-Content-Type-Options": "nosniff",
    });
  });
  app.post("/api/forgot", async (c) => {
    if (!mail) throw new WikiError(404, "This wiki sends no email. Ask its owner for a new address to sign in.");
    const { email } = z.object({ email: z.string().max(254) }).parse(await c.req.json());
    await mail.forgot(email);
    return c.json({});
  });
  app.get("/api/oidc/start", async (c) => {
    if (!oidc) throw new WikiError(404, "This wiki has no identity provider.");
    const { address, kept } = await oidc.start();
    // Lax, because the browser comes back from another site, which a strict cookie does not follow.
    setCookie(c, COMING_BACK, kept, { httpOnly: true, sameSite: "Lax", path: "/api/oidc", maxAge: 600, secure: overHttps(c.req) });
    return c.redirect(address);
  });
  app.get("/api/oidc/callback", async (c) => {
    if (!oidc) throw new WikiError(404, "This wiki has no identity provider.");
    const kept = getCookie(c, COMING_BACK) ?? "";
    deleteCookie(c, COMING_BACK, { path: "/api/oidc" });
    try {
      const token = await oidc.finish(new URL(c.req.url).searchParams, kept);
      setCookie(c, COOKIE, token, { httpOnly: true, sameSite: "Strict", path: "/", maxAge: 60 * 60 * 24 * 30, secure: overHttps(c.req) });
      return c.redirect("/");
    } catch (error) {
      if (!(error instanceof WikiError)) console.error(error);
      const reason = error instanceof WikiError ? error.message : "The identity provider did not answer as expected. The reason is in the log of the wiki.";
      setCookie(c, REFUSED, reason.slice(0, 500), { httpOnly: true, sameSite: "Strict", path: "/api/sign-in", maxAge: 60, secure: overHttps(c.req) });
      return c.redirect("/sign-in");
    }
  });

  const signedIn = async (c: any, next: () => Promise<void>) => {
    const bearer = /^Bearer (.+)$/i.exec(c.req.header("authorization") ?? "")?.[1];
    const token = bearer ?? getCookie(c, COOKIE);
    let user = token ? await principals.byToken(token) : null;
    // A visitor reads, and tells the wiki that a page was opened, which says nothing about who opened it.
    const open = c.req.method === "GET" ? FOR_VISITORS.test(c.req.path) : c.req.method === "POST" && c.req.path === "/api/read";
    if (!user && open && await principals.isPublic()) user = VISITOR;
    if (!user) throw new WikiError(401, "Sign in first.");
    c.set("user", user);
    c.set("view", new View(wiki, user, await principals.hidden(user)));
    await next();
  };
  app.use("/api/*", signedIn);
  app.use("/render/*", signedIn);
  app.use("/raw/*", signedIn);

  app.delete("/api/session", async (c) => {
    await principals.signOut(getCookie(c, COOKIE) ?? "");
    deleteCookie(c, COOKIE, { path: "/" });
    return c.json({});
  });
  app.get("/api/me", async (c) => {
    const user = c.get("user");
    const visitor = user.id === VISITOR.id;
    return c.json({
      ...user, ...(await principals.account(user.id)), visitor,
      notices: visitor ? 0 : await notices.unread(user, c.get("view").hidden), sends_mail: Boolean(mail),
      can: { propose: atLeast(user, "proposer"), publish: atLeast(user, "editor"), manage: atLeast(user, "owner"), comment: !visitor && mayComment(user) },
      // A question by meaning goes to a model that may cost money, so a visitor does not ask it.
      drawio: drawio ?? null, stories: wiki.stories.available, meaning: Boolean(meaning) && !visitor, provider: Boolean(oidc),
      // The words of a question for papers leave the wiki, so only who writes in it asks.
      sources: Boolean(sources) && atLeast(user, "proposer"),
      // The name, the logo and the menu of the owner, so that the shell asks once.
      wiki: await settings.shown(c.get("view"), await open()),
    });
  });
  app.post("/api/account", async (c) => {
    const input = z.object({ email: z.string().max(254).optional(), current: z.string().max(1000).optional(), password: z.string().max(1000) }).parse(await c.req.json());
    const token = await principals.setPassword(c.get("user"), input);
    setCookie(c, COOKIE, token, { httpOnly: true, sameSite: "Strict", path: "/", maxAge: 60 * 60 * 24 * 30, secure: overHttps(c.req) });
    return c.json({});
  });

  // The second factor of whoever signs in with a password. The secret and the recovery codes are answered once.
  app.post("/api/account/second-factor/start", async (c) => {
    const { current } = z.object({ current: z.string().max(1000) }).parse(await c.req.json());
    // The app lists the code under the name that the person sees in the address of the wiki.
    return c.json(await principals.startSecondFactor(person(c.get("user")), { current, issuer: new URL(c.req.url).hostname }));
  });
  app.post("/api/account/second-factor/confirm", async (c) => {
    const { code } = z.object({ code: z.string().max(100) }).parse(await c.req.json());
    return c.json({ recovery_codes: await principals.confirmSecondFactor(person(c.get("user")), code) });
  });
  app.post("/api/account/second-factor/off", async (c) => {
    const input = z.object({ current: z.string().max(1000).optional(), code: z.string().max(100) }).parse(await c.req.json());
    await principals.turnOffSecondFactor(person(c.get("user")), input);
    return c.json({});
  });
  app.post("/api/account/second-factor/recovery-codes", async (c) => {
    const { code } = z.object({ code: z.string().max(100) }).parse(await c.req.json());
    return c.json({ recovery_codes: await principals.renewRecoveryCodes(person(c.get("user")), code) });
  });

  app.post("/api/account/mail", async (c) => {
    const { mail: setting } = z.object({ mail: z.enum(["each", "off"]) }).parse(await c.req.json());
    await principals.setMail(person(c.get("user")), setting);
    return c.json({});
  });
  app.post("/api/account/language", async (c) => {
    const { language } = z.object({ language: z.enum(["en", "pt"]) }).parse(await c.req.json());
    await principals.setLanguage(person(c.get("user")), language);
    return c.json({});
  });
  app.get("/api/notices", async (c) => c.json(await notices.of(c.get("user"), c.get("view").hidden)));
  app.post("/api/notices/read", async (c) => {
    const { ids } = z.object({ ids: z.array(z.number().int()).max(100).optional() }).parse(await c.req.json());
    await notices.read(c.get("user"), ids);
    return c.json({});
  });
  app.get("/api/following", async (c) => c.json(await notices.followed(c.get("user"), c.get("view").hidden)));
  // A document by its path, or a folder: `concepts/`, and the empty text for the whole wiki.
  app.post("/api/follow", async (c) => {
    const input = z.object({ path: z.string().optional(), folder: z.string().max(400).optional(), on: z.boolean() }).parse(await c.req.json());
    const user = person(c.get("user"));
    const what = input.path === undefined ? { folder: input.folder ?? "" } : { document: (await c.get("view").read(input.path)).id as number };
    await (input.on ? notices.follow(user, what) : notices.unfollow(user, what));
    return c.json({});
  });
  app.get("/api/favorites", async (c) => c.json(await favorites.of(person(c.get("user")), c.get("view"))));
  app.post("/api/favorite", async (c) => {
    const { path, on } = z.object({ path: z.string(), on: z.boolean() }).parse(await c.req.json());
    const user = person(c.get("user"));
    await favorites.set(user, await c.get("view").read(path), on);
    return c.json({});
  });
  app.get("/api/documents", async (c) => c.json(await c.get("view").list()));
  app.get("/api/document", async (c) => {
    const view = c.get("view");
    const document = await view.read(c.req.query("path") ?? "");
    const user = c.get("user");
    const [links, backlinks, page, origin, follows, views, limits] = await Promise.all([
      view.outgoing(document.id), document.deleted ? [] : view.backlinks(document.id),
      document.kind === "page" ? view.finder(document.path).then((find) => renderPage(document.content, find)) : null,
      view.origin(document), notices.follows(user, { id: document.id, path: document.path }),
      // How many times it was opened is for the people of the wiki.
      user.id === VISITOR.id ? null : reads.of(document.id),
      // Whether only some read it, and whether only some change it. Who they are is for the owner, in Access.
      user.id === VISITOR.id ? null : principals.limits(document.path),
    ]);
    return c.json({ ...document, ...page, ...origin, links, backlinks, follows, views, limits, may_publish: mayPublish(user, [document.path]) });
  });
  // The screen of a document says that it was opened. The answer of `/api/document` is also
  // asked by an editor and by each diagram of a page, which are not readings.
  app.post("/api/read", async (c) => {
    const { path } = z.object({ path: z.string() }).parse(await c.req.json());
    await reads.opened(c.get("view"), path);
    return c.json({});
  });
  app.get("/api/history", async (c) => c.json(await c.get("view").history(c.req.query("path") ?? "")));
  app.get("/api/revisions/:id", async (c) => c.json(await c.get("view").revision(number(c.req.param("id")))));
  app.post("/api/revisions/:id/restore", async (c) => c.json(await c.get("view").restore(number(c.req.param("id")))));
  app.post("/api/preview", async (c) => {
    const { path, content } = z.object({ path: z.string(), content: z.string() }).parse(await c.req.json());
    return c.json(renderPage(content, await c.get("view").finder(path)));
  });
  // What the wiki has that is close to a text being written. POST because a paragraph does not fit in an address.
  app.post("/api/related", async (c) => {
    requireRole(c.get("user"), "proposer");
    const { path, text } = z.object({ path: z.string().max(1000), text: z.string().max(20_000) }).parse(await c.req.json());
    return c.json(await c.get("view").related(text, path));
  });
  // Papers to cite, from Crossref. Only when the installation turned it on, and only at the press of a button.
  app.get("/api/sources", async (c) => {
    requireRole(c.get("user"), "proposer");
    if (!sources) throw new WikiError(404, "This wiki does not ask for papers. Its installation turns it on with SOURCES=crossref.");
    return c.json(await sources.search(c.req.query("q") ?? ""));
  });
  app.get("/api/story", async (c) => c.json(await c.get("view").published(c.req.query("path") ?? "")));
  // POST because the content of a story does not fit in an address.
  app.post("/api/story", async (c) => {
    requireRole(c.get("user"), "reader");
    const { path, content } = z.object({ path: z.string(), content: z.string().max(1024 * 1024) }).parse(await c.req.json());
    return c.json(await c.get("view").story(path, content));
  });
  app.get("/api/search", async (c) => c.json(await c.get("view").search(c.req.query("q") ?? "")));
  app.get("/api/close", async (c) => c.json(await meaning?.search(c.req.query("q") ?? "", 10, c.get("view").hidden) ?? []));
  app.get("/api/graph", async (c) => c.json(await c.get("view").graph()));
  app.get("/api/upkeep", async (c) => c.json({ ...(await c.get("view").upkeep()), comments: await comments.open(c.get("view")), reading: await reads.summary(c.get("view")), mirror: mirror?.problem ?? "", meaning: meaning?.problem ?? "", mail: mail?.problem ?? "" }));
  app.get("/api/export", async (c) => c.body(await zipOf(await c.get("view").contents()), 200, {
    "Content-Type": "application/zip", "Content-Disposition": `attachment; filename="wiki-${new Date().toISOString().slice(0, 10)}.zip"`,
  }));

  app.get("/api/changes", async (c) => c.json(await c.get("view").changes(c.req.query("status"))));
  app.post("/api/changes", async (c) => {
    const input = changeSchema.parse(await c.req.json());
    return c.json(await c.get("view").submit({ ...input, edits: input.edits as EditInput[] }));
  });
  // Save the text that several people write, as the server has it, under the name of who saves.
  app.post("/api/together/save", async (c) => {
    if (!together) throw new WikiError(404, "This wiki has no sessions of writing together.");
    const input = z.object({
      path: z.string(), message: z.string().max(2000), publish: z.boolean(), vector: z.string().max(200_000),
      base: z.number().int().optional(), edits: z.array(editSchema).max(50).default([]),
    }).parse(await c.req.json());
    return c.json(await together.save(c.get("view"), c.get("user"), { ...input, edits: input.edits as EditInput[] }));
  });
  app.post("/api/check", async (c) => {
    requireRole(c.get("user"), "proposer");
    const { edits } = changeSchema.pick({ edits: true }).parse(await c.req.json());
    return c.json(await c.get("view").check(edits as EditInput[]));
  });
  app.get("/api/changes/:id", async (c) => c.json(await c.get("view").change(number(c.req.param("id")))));
  app.post("/api/changes/:id/:decision{approve|reject}", async (c) => {
    const { note } = z.object({ note: z.string().max(2000).default("") }).parse(await c.req.json());
    await c.get("view")[c.req.param("decision") as "approve" | "reject"](number(c.req.param("id")), note);
    return c.json({});
  });

  app.get("/api/comments", async (c) => {
    const path = c.req.query("path") ?? "";
    const [list, find, names] = await Promise.all([comments.of(c.get("view"), path), c.get("view").finder(path), principals.people()]);
    return c.json(list.map((one) => ({ ...one, html: markMentions(renderPage(one.text, find, `c${one.id}`).html, names) })));
  });
  app.post("/api/comments", async (c) => {
    const input = z.object({ path: z.string(), text: z.string(), reply_to: z.number().int().nullable().optional(), passage: PASSAGE.nullable().optional() }).parse(await c.req.json());
    return c.json(await comments.add(c.get("view"), input));
  });
  // The names that a comment can mention: the people of the wiki, and never the agents.
  app.get("/api/people", async (c) => {
    person(c.get("user"));
    return c.json(await principals.people());
  });

  app.get("/api/highlights", async (c) => {
    const path = c.req.query("path");
    return c.json(path === undefined ? await highlights.all(c.get("view")) : await highlights.of(c.get("view"), path));
  });
  app.post("/api/highlights", async (c) => {
    const input = PASSAGE.extend({ path: z.string(), note: z.string().optional() }).parse(await c.req.json());
    return c.json(await highlights.add(c.get("view"), input));
  });
  app.post("/api/highlights/:id", async (c) => {
    const { note } = z.object({ note: z.string() }).parse(await c.req.json());
    await highlights.note(c.get("user"), number(c.req.param("id")), note);
    return c.json({});
  });
  app.delete("/api/highlights/:id", async (c) => {
    await highlights.remove(c.get("user"), number(c.req.param("id")));
    return c.json({});
  });
  app.post("/api/comments/:id/resolve", async (c) => {
    const { resolved } = z.object({ resolved: z.boolean() }).parse(await c.req.json());
    await comments.resolve(c.get("view"), number(c.req.param("id")), resolved);
    return c.json({});
  });
  app.delete("/api/comments/:id", async (c) => {
    await comments.remove(c.get("view"), number(c.req.param("id")));
    return c.json({});
  });

  app.get("/api/access", async (c) => {
    requireRole(c.get("user"), "owner");
    const [list, calls, closed, groups, visitors] = await Promise.all([principals.list(), principals.calls(), principals.closed(), principals.groups(), principals.isPublic()]);
    return c.json({ principals: list, calls, closed, groups, visitors });
  });
  app.post("/api/visitors", async (c) => {
    requireRole(c.get("user"), "owner");
    const { on } = z.object({ on: z.boolean() }).parse(await c.req.json());
    await principals.setPublic(on);
    return c.json({});
  });
  // The name, the logo and the menu of the wiki. Only the owner sets them.
  app.get("/api/settings", async (c) => {
    requireRole(c.get("user"), "owner");
    return c.json(await settings.forOwner(c.get("view"), await open()));
  });
  app.post("/api/settings", async (c) => {
    requireRole(c.get("user"), "owner");
    const input = z.object({
      name: z.string().max(1000), logo: z.string().max(1000).nullable(),
      menu: z.array(z.object({ label: z.string().max(1000), to: z.string().max(4000) })).max(100),
    }).parse(await c.req.json());
    await settings.save(input, c.get("view"), await open());
    return c.json({});
  });
  app.post("/api/access/:id/renew", async (c) => {
    requireRole(c.get("user"), "owner");
    const { send } = z.object({ send: z.boolean().optional() }).parse(await c.req.json().catch(() => ({})));
    const id = number(c.req.param("id"));
    if (send && !mail) throw new WikiError(409, NO_MAIL);
    const token = await principals.renew(id);
    return c.json({ token, ...(send ? await post(mail, id, token, c.get("user")) : {}) });
  });
  app.post("/api/access", async (c) => {
    requireRole(c.get("user"), "owner");
    const input = z.object({
      name: z.string(), kind: z.enum(["person", "agent"]), role: z.enum(ROLES).exclude(["owner"]), publish_under: z.array(z.string()).default([]), email: z.string().optional(),
      /** Send the address to sign in to the email of the person. */
      send: z.boolean().optional(),
    }).parse(await c.req.json());
    const { send, ...person } = input;
    if (send && !mail) throw new WikiError(409, NO_MAIL);
    const created = await principals.create(person);
    return c.json({ ...created, ...(send ? await post(mail, created.principal.id, created.token, c.get("user")) : {}) });
  });
  app.post("/api/access/:id/email", async (c) => {
    requireRole(c.get("user"), "owner");
    const { email } = z.object({ email: z.string() }).parse(await c.req.json());
    await principals.setEmail(number(c.req.param("id")), email);
    return c.json({});
  });
  app.delete("/api/access/:id", async (c) => {
    requireRole(c.get("user"), "owner");
    await principals.revoke(number(c.req.param("id")));
    return c.json({});
  });
  // The addresses that the wiki tells when something happens. Only the owner names them.
  app.get("/api/webhooks", async (c) => {
    requireRole(c.get("user"), "owner");
    return c.json({ webhooks: await hooks.list(), events: EVENTS });
  });
  app.post("/api/webhooks", async (c) => {
    requireRole(c.get("user"), "owner");
    return c.json(await hooks.create(z.object({ url: z.string(), events: z.array(z.string()).max(10) }).parse(await c.req.json())));
  });
  app.post("/api/webhooks/:id/test", async (c) => {
    requireRole(c.get("user"), "owner");
    return c.json(await hooks.test(number(c.req.param("id"))));
  });
  app.delete("/api/webhooks/:id", async (c) => {
    requireRole(c.get("user"), "owner");
    await hooks.remove(number(c.req.param("id")));
    return c.json({});
  });
  app.post("/api/closed", async (c) => {
    requireRole(c.get("user"), "owner");
    const { folder, readers, groups, mode } = z.object({
      /** A folder, or the path of one document. */
      folder: z.string().max(1000), readers: z.array(z.number().int()), groups: z.array(z.number().int()).default([]), mode: z.enum(["read", "write"]).default("read"),
    }).parse(await c.req.json());
    await principals.close(folder, readers, groups, mode);
    return c.json({});
  });
  const GROUP = z.object({ name: z.string().max(200), members: z.array(z.number().int()).max(10_000) });
  app.post("/api/groups", async (c) => {
    requireRole(c.get("user"), "owner");
    return c.json(await principals.keepGroup(GROUP.parse(await c.req.json())));
  });
  app.post("/api/groups/:id", async (c) => {
    requireRole(c.get("user"), "owner");
    return c.json(await principals.keepGroup({ id: number(c.req.param("id")), ...GROUP.parse(await c.req.json()) }));
  });
  app.delete("/api/groups/:id", async (c) => {
    requireRole(c.get("user"), "owner");
    await principals.removeGroup(number(c.req.param("id")));
    return c.json({});
  });
  app.delete("/api/closed/:id", async (c) => {
    requireRole(c.get("user"), "owner");
    await principals.open(number(c.req.param("id")));
    return c.json({});
  });
  app.all("/api/*", () => {
    throw new WikiError(404, "There is no such address in the API.");
  });

  // A story runs its own script, so it has an origin of its own: it cannot read the wiki, its
  // cookie or the network, even when someone opens its address outside the frame.
  app.get("/render/:hash", async (c) => {
    const page = await wiki.stories.page(c.req.param("hash"));
    if (!page) throw new WikiError(404, "This story is not built.");
    return c.body(page, 200, {
      "Content-Type": "text/html; charset=utf-8", "Cache-Control": "private, max-age=31536000, immutable",
      "Content-Security-Policy": "sandbox allow-scripts allow-downloads; frame-ancestors 'self'",
    });
  });
  app.get("/raw/:revision", async (c) => {
    const revision = await c.get("view").revision(number(c.req.param("revision")));
    const extension = extensionOf(revision.path);
    const type = revision.kind === "image" ? IMAGE_TYPES[extension] : revision.kind === "file" ? FILE_TYPES[extension] : undefined;
    if (!type) throw new WikiError(404, "This revision is not an image or a file.");
    // An image is shown inside a page. A file is only ever saved: the browser does not open it
    // as a page of the wiki, whatever is inside it.
    const name = revision.path.slice(revision.path.lastIndexOf("/") + 1);
    return c.body(Buffer.from(revision.content, "base64"), 200, {
      "Content-Type": type, "Cache-Control": "private, max-age=31536000, immutable", "Content-Security-Policy": "default-src 'none'; sandbox",
      "X-Content-Type-Options": "nosniff",
      ...(revision.kind === "file" ? { "Content-Disposition": `attachment; filename*=UTF-8''${encodeURIComponent(name)}` } : {}),
    });
  });

  // What a crawler and a reader of feeds ask for. Each answers for a visitor, whoever asks.
  const pages = new Public(wiki, principals, address ?? "", (view) => settings.brand(view));
  app.get("/robots.txt", async (c) => c.text(await pages.robots(), 200, { "Cache-Control": "no-cache" }));
  app.get("/sitemap.xml", async (c) => {
    const sitemap = await pages.sitemap();
    return sitemap === null ? c.text("Not found", 404) : c.body(sitemap, 200, { "Content-Type": "application/xml; charset=utf-8", "Cache-Control": "no-cache" });
  });
  app.get("/feed.xml", async (c) => {
    const feed = await pages.feed();
    return feed === null ? c.text("Not found", 404) : c.body(feed, 200, { "Content-Type": "application/atom+xml; charset=utf-8", "Cache-Control": "no-cache" });
  });

  app.get("/*", async (c) => {
    const asked = normalize(decodeURIComponent(c.req.path)).replace(/^\/+/, "");
    const type = TYPES[extname(asked)];
    // `/w/…` is always a page of the wiki, whatever its extension.
    if (type && !asked.startsWith("w/") && !asked.startsWith("..") && existsSync(join(web, asked))) {
      const immutable = asked.startsWith("assets/");
      return c.body(await readFile(join(web, asked)), 200, {
        "Content-Type": type, "Cache-Control": immutable ? "public, max-age=31536000, immutable" : "no-cache",
      });
    }
    if (asked.startsWith("assets/") || asked.startsWith("excalidraw/")) return c.text("Not found", 404);
    const index = await readFile(join(web, "index.html"), "utf8").catch(() => null);
    if (!index) return c.text("The screens are not built. Run `pnpm build`.", 503);
    // A document of a public wiki goes drawn in the page, for whoever runs no script. The few
    // words around it are in the language that the browser asks for first, as the screens are.
    const document = asked === "" || asked.startsWith("w/")
      ? await pages.page(index, asked === "" ? null : asked.slice(2), languageOf(c.req.header("accept-language"))) : null;
    if (document) return c.html(document, 200, { "Cache-Control": "no-cache", Vary: "Accept-Language" });
    // The page of the screens alone says nothing, so no search engine keeps it.
    return c.html(index, 200, { "Cache-Control": "no-cache", "X-Robots-Tag": "noindex" });
  });

  return app;
}

function overHttps(request: { url: string; header: (name: string) => string | undefined }): boolean {
  return new URL(request.url).protocol === "https:" || request.header("x-forwarded-proto") === "https";
}

/** The words of a page that a person chose, and the words around them. */
const PASSAGE = z.object({ quote: z.string().max(20_000), prefix: z.string().max(200).optional(), suffix: z.string().max(200).optional() });

function number(value: string): number {
  const result = Number(value);
  if (!Number.isInteger(result) || result < 1 || result > 2_147_483_647) throw new WikiError(400, `\`${value}\` is not a number of the wiki.`);
  return result;
}

/** Only a person who signed in has an account: not a visitor, and not an agent. */
function person(user: Principal): Principal {
  if (user.id === VISITOR.id || user.kind !== "person") throw new WikiError(403, "Only a person who signed in does this.");
  return user;
}

const NO_MAIL = "This wiki sends no email. Give the address to the person yourself.";

/**
 * Send to a person the address that signs them in. The address is made already, so a message
 * that fails is said beside it and the owner still has the address to give.
 */
async function post(mail: Mail | undefined, id: number, token: string, by: Principal): Promise<{ sent: boolean; mail_problem?: string }> {
  try {
    await mail?.invite(id, token, by);
    return { sent: true };
  } catch (error) {
    return { sent: false, mail_problem: error instanceof Error ? error.message : String(error) };
  }
}
