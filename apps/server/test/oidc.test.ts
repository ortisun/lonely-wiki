import { type Server, createServer } from "node:http";
import { createHash } from "node:crypto";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { SignJWT, exportJWK, generateKeyPair } from "jose";
import { afterEach, beforeEach, expect, it } from "vitest";

import { createApp } from "../src/app.ts";
import { openDb } from "../src/db.ts";
import { Oidc, type OidcOptions } from "../src/oidc.ts";
import { Principals } from "../src/principals.ts";
import { Stories } from "../src/stories.ts";
import { Wiki } from "../src/wiki.ts";

// A provider that signs in whoever `claims` says, and checks what the wiki sends as one does.
let server: Server;
let issuer: string;
let claims: Record<string, unknown>;
let principals: Principals;
let wiki: Wiki;
let challenge: string;
let nonce: string;
let signer: CryptoKey;
const base = "http://wiki.test";

beforeEach(async () => {
  const { publicKey, privateKey } = await generateKeyPair("RS256");
  signer = privateKey;
  claims = { sub: "1", email: "eva@example.com", email_verified: true, name: "Eva" };
  server = createServer(async (request, response) => {
    const send = (body: unknown, status = 200) => response.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(body));
    if (request.url === "/.well-known/openid-configuration") return send({ issuer, authorization_endpoint: `${issuer}/authorize`, token_endpoint: `${issuer}/token`, jwks_uri: `${issuer}/keys` });
    if (request.url === "/keys") return send({ keys: [{ ...(await exportJWK(publicKey)), alg: "RS256", use: "sig" }] });
    let body = "";
    for await (const piece of request) body += piece;
    const form = new URLSearchParams(body);
    const proven = createHash("sha256").update(form.get("code_verifier") ?? "").digest("base64url") === challenge;
    const known = request.headers.authorization === `Basic ${Buffer.from("wiki:hush").toString("base64")}`;
    if (!proven || !known || form.get("code") !== "good" || form.get("redirect_uri") !== `${base}/api/oidc/callback`) return send({ error: "invalid_grant" }, 400);
    return send({ id_token: await new SignJWT({ iss: issuer, aud: "wiki", nonce, ...claims }).setProtectedHeader({ alg: "RS256" }).setIssuedAt().setExpirationTime("5m").sign(signer) });
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  issuer = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
  const db = await openDb({});
  wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) }));
  principals = new Principals(db);
});
afterEach(() => server.close());

const cookies = (response: Response) => response.headers.getSetCookie().map((one) => one.split(";")[0]).join("; ");

/** Go to the provider and come back, as a browser does. Gives who the wiki says it is, or why not. */
async function signIn(options: Partial<OidcOptions> = {}, alter: (back: URL) => void = () => undefined) {
  const app = createApp({ wiki, principals, web: "/nowhere", oidc: new Oidc(principals, { issuer, clientId: "wiki", clientSecret: "hush", wiki: base, ...options }) });
  const start = await app.request(`${base}/api/oidc/start`);
  const address = new URL(start.headers.get("location") as string);
  challenge = address.searchParams.get("code_challenge") as string;
  nonce = address.searchParams.get("nonce") as string;
  const back = new URL(`${base}/api/oidc/callback?code=good&state=${address.searchParams.get("state")}`);
  alter(back);
  const response = await app.request(back.href, { headers: { cookie: cookies(start) } });
  const cookie = cookies(response);
  if (response.headers.get("location") !== "/") return (await (await app.request(`${base}/api/sign-in`, { headers: { cookie } })).json()).refused as string;
  return { app, cookie, me: await (await app.request(`${base}/api/me`, { headers: { cookie } })).json() };
}

it("finds a person by the email the owner gave, and then by the identity", async () => {
  expect(await signIn()).toMatch(/eva@example.com has no access/);
  const { principal } = await principals.create({ name: "Eva L", kind: "person", role: "editor", email: "Eva@Example.com" });
  expect(await signIn()).toMatchObject({ me: { name: "Eva L", role: "editor", id: principal.id } });
  claims = { ...claims, email: "new@example.com" };
  expect(await signIn()).toMatchObject({ me: { id: principal.id } });
  // The old email now belongs to another identity, which gets nothing from it.
  claims = { sub: "2", email: "eva@example.com", email_verified: true };
  expect(await signIn()).toMatch(/has no access/);
});

it("ends a session on signing out, and for a revoked access, which a role for everyone does not bring back", async () => {
  const session = await signIn({ role: "reader" });
  if (typeof session === "string") throw new Error(session);
  expect(session.me).toMatchObject({ name: "Eva", role: "reader" });
  const me = () => session.app.request(`${base}/api/me`, { headers: { cookie: session.cookie } });
  await session.app.request(`${base}/api/session`, { method: "DELETE", headers: { cookie: session.cookie, "content-type": "application/json" } });
  expect((await me()).status).toBe(401);
  const again = await signIn({ role: "reader" });
  if (typeof again === "string") throw new Error(again);
  await principals.revoke(again.me.id);
  expect((await again.app.request(`${base}/api/me`, { headers: { cookie: again.cookie } })).status).toBe(401);
  expect(await signIn({ role: "reader" })).toMatch(/has no access/);
  await principals.create({ name: "Eva again", kind: "person", role: "reader", email: "eva@example.com" });
  expect(await signIn()).toMatchObject({ me: { name: "Eva again" } });
});

it("trusts an email only when the provider confirms it, or the owner says so", async () => {
  await principals.create({ name: "Eva L", kind: "person", role: "editor", email: "eva@example.com" });
  claims = { sub: "1", email: "eva@example.com", email_verified: false };
  expect(await signIn()).toMatch(/provider confirms your email/);
  expect(await signIn({ trustEmail: true })).toMatch(/has no access/);
  claims = { sub: "1", email: "eva@example.com" };
  expect(await signIn({ role: "reader" })).toMatch(/provider confirms/);
  expect(await signIn({ trustEmail: true })).toMatchObject({ me: { name: "Eva L" } });
});

it("refuses an answer that is not for this sign-in, this wiki or this provider", async () => {
  await principals.create({ name: "Eva L", kind: "person", role: "editor", email: "eva@example.com" });
  const good = { ...claims };
  expect(await signIn({}, (back) => back.searchParams.set("state", "x"))).toMatch(/another browser/);
  claims = { ...good };
  expect(await signIn({}, (back) => { back.searchParams.delete("code"); back.searchParams.set("error", "access_denied"); })).toMatch(/access_denied/);
  claims = { ...good, nonce: "another" };
  expect(await signIn()).toMatch(/another sign-in/);
  for (const wrong of [{ aud: "other" }, { iss: "http://elsewhere" }]) {
    claims = { ...good, ...wrong };
    expect(await signIn()).toMatch(/log of the wiki/);
  }
  claims = { ...good };
  signer = (await generateKeyPair("RS256")).privateKey;
  expect(await signIn()).toMatch(/log of the wiki/);
  claims = { ...good };
  expect(await signIn({ clientSecret: "wrong" })).toMatch(/log of the wiki/);
});
