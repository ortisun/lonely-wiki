// Sign-in with an identity provider: the address that sends the browser to the provider, and
// the one that takes the person back. The provider is a server that this file starts on this
// machine, before the two wikis start, because its address is in their environment.
//
// The wiki makes a state, a nonce and a verifier by chance at each sign-in. So most requests
// here come back with a cookie that this file writes itself, `s.n.v`, and the provider signs
// tokens for the nonce `n`. One sign-in goes the whole way, as a browser does: it is asked
// outside `ask`, and what it said goes into the lines to compare, with the values made by
// chance written as their shape, as the note of a request to `/health`.
//
// What each wiki asked the provider is compared too, in the same notes: the address, the
// method, the headers that the wiki chose and the body. The header `user-agent` is left out:
// the Node server sends `node`, and `jose/v6.3.1` for the keys, and the Rust server sends
// `lonely-wiki` (docs/server-in-rust.md, "Where the two servers differ today").
import { createHash, createHmac, generateKeyPairSync, sign as signWith } from "node:crypto";
import { createServer } from "node:http";

const b64u = (value) => Buffer.from(typeof value === "string" ? value : JSON.stringify(value)).toString("base64url");
const rsa = generateKeyPairSync("rsa", { modulusLength: 2048 });
const other = generateKeyPairSync("rsa", { modulusLength: 2048 });
const stranger = generateKeyPairSync("rsa", { modulusLength: 2048 });
const curve = generateKeyPairSync("ec", { namedCurve: "P-256" });
const edwards = generateKeyPairSync("ed25519");
const published = {
  keys: [
    { ...rsa.publicKey.export({ format: "jwk" }), kid: "rsa", alg: "RS256", use: "sig" },
    // A key of RSA that names no algorithm verifies any of them. A token of RSA that names no
    // key then fits two keys, and is refused.
    { ...other.publicKey.export({ format: "jwk" }), kid: "other" },
    { ...curve.publicKey.export({ format: "jwk" }), kid: "curve" },
    { ...edwards.publicKey.export({ format: "jwk" }), kid: "edwards", use: "sig" },
  ],
};
const SIGNERS = {
  RS256: (text, key = rsa) => signWith("sha256", Buffer.from(text), key.privateKey),
  PS256: (text, key = rsa) => signWith("sha256", Buffer.from(text), { key: key.privateKey, padding: 6, saltLength: 32 }),
  ES256: (text) => signWith("sha256", Buffer.from(text), { key: curve.privateKey, dsaEncoding: "ieee-p1363" }),
  EdDSA: (text) => signWith(null, Buffer.from(text), edwards.privateKey),
  HS256: (text) => createHmac("sha256", SECRET).update(text).digest(),
  none: () => Buffer.alloc(0),
};
const CLIENT = "the wiki";
const SECRET = "hush & more";

// How the provider behaves now, which a step of the file changes, and what it was asked.
const how = {};
const asked = [];
const reset = () => {
  for (const name of Object.keys(how)) delete how[name];
  Object.assign(how, {
    discovery: 200, says: {}, keys: 200, code: 200, answer: null, alg: "RS256", kid: "rsa", key: undefined, header: {},
    claims: { sub: "1", email: "eva@example.com", email_verified: true, name: "Eva" }, nonce: "n", challenge: null, from: 0, lasts: 300,
  });
  asked.length = 0;
};
reset();

const provider = createServer((request, response) => {
  const chunks = [];
  request.on("data", (chunk) => chunks.push(chunk));
  request.on("end", () => {
    const issuer = `http://127.0.0.1:${provider.address().port}`;
    const body = Buffer.concat(chunks).toString("utf8");
    const form = new URLSearchParams(body);
    // The verifier of a whole sign-in is made by chance: what is compared is whether it proves the challenge.
    const proven = how.challenge ? createHash("sha256").update(form.get("code_verifier") ?? "").digest("base64url") === how.challenge : null;
    if (proven !== null) form.set("code_verifier", proven ? "<proven>" : "<not proven>");
    // The address of the wiki is in the form with its port, which is another at each run.
    const sent = String(proven === null ? body : form).replace(/(127\.0\.0\.1%3A)\d+/g, "$1<port>");
    asked.push(`${request.method} ${request.url} accept=${request.headers.accept} type=${request.headers["content-type"]} authorization=${request.headers.authorization} ${sent}`);
    const send = (status, value, headers = {}) => response.writeHead(status, { "content-type": "application/json", ...headers }).end(typeof value === "string" ? value : JSON.stringify(value));
    if (request.url === "/.well-known/openid-configuration") {
      if (typeof how.discovery === "string") return send(200, how.discovery);
      if (how.discovery !== 200) return send(how.discovery, {});
      return send(200, { issuer, authorization_endpoint: `${issuer}/authorize?tenant=main`, token_endpoint: `${issuer}/token`, jwks_uri: `${issuer}/keys`, ...how.says });
    }
    if (request.url === "/keys") {
      if (how.keys === "moved") return send(302, "", { location: `${issuer}/keys-elsewhere` });
      if (typeof how.keys === "string") return send(200, how.keys);
      return send(how.keys, how.keys === 200 ? published : {});
    }
    if (request.url === "/keys-elsewhere") return send(200, published);
    if (request.url === "/token-elsewhere") return send(200, {});
    if (request.url !== "/token") return send(404, {});
    if (how.code === "moved") return send(307, "", { location: `${issuer}/token-elsewhere` });
    if (how.answer !== null) return send(how.code, how.answer);
    const known = request.headers.authorization === `Basic ${Buffer.from(`${encodeURIComponent(CLIENT)}:${encodeURIComponent(SECRET)}`).toString("base64")}`;
    const here = /^http:\/\/127\.0\.0\.1:\d+\/api\/oidc\/callback$/.test(form.get("redirect_uri") ?? "");
    const right = proven ?? form.get("code_verifier") === "v";
    if (!known) return send(401, { error: "invalid_client" });
    if (!here || !right || form.get("code") !== "good" || form.get("grant_type") !== "authorization_code") return send(400, { error: "invalid_grant" });
    const now = Math.floor(Date.now() / 1000);
    const header = b64u({ alg: how.alg, ...(how.kid ? { kid: how.kid } : {}), ...how.header });
    const claims = b64u({ iss: issuer, aud: CLIENT, nonce: how.nonce, iat: now + how.from, exp: now + how.from + how.lasts, ...how.claims });
    return send(200, { id_token: `${header}.${claims}.${SIGNERS[how.alg](`${header}.${claims}`, how.key).toString("base64url")}`, token_type: "Bearer", access_token: "unused" });
  });
});
await new Promise((done) => provider.listen(0, "127.0.0.1", done));
provider.unref();

export const env = {
  OIDC_ISSUER: `http://127.0.0.1:${provider.address().port}/`,
  OIDC_CLIENT_ID: CLIENT,
  OIDC_CLIENT_SECRET: SECRET,
  OIDC_ROLE: "reader",
};

/** A value made by chance, as its shape: 43 letters of base64url. */
const shape = (value) => (/^[A-Za-z0-9_-]{43}$/.test(value ?? "") ? "<43 letters>" : String(value));

export default async function oidc({ ask, base, ownerToken }) {
  reset();
  // What the provider was asked since the last time, as the note of a request that says nothing else.
  const told = async (what) => {
    await ask("GET", "/health", { note: `${what}: the provider was asked ${JSON.stringify(asked)}` });
    asked.length = 0;
  };
  const kept = "lonely_wiki_sign_in=s.n.v";
  /** Comes back from the provider with the cookie that this file wrote. */
  const back = async (query, options = {}) => {
    const answer = await ask("GET", `/api/oidc/callback?${query}`, { cookie: kept, ...options });
    await told("after it");
    return answer;
  };
  const good = "code=good&state=s";
  const owner = (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie;

  // Only a GET, and without a sign-in.
  await ask("POST", "/api/oidc/start");
  await ask("POST", "/api/oidc/callback");
  await ask("DELETE", "/api/oidc/start", { cookie: owner });

  // A provider that does not describe itself. Nothing of it is kept, so the next step asks again.
  how.discovery = 500;
  await ask("GET", "/api/oidc/start");
  await back(good);
  how.discovery = "<html>not JSON</html>";
  await ask("GET", "/api/oidc/start");
  await back(good);
  how.discovery = 200;
  how.says = { issuer: "http://elsewhere.test" };
  await ask("GET", "/api/oidc/start");
  await back(good);
  how.says = { jwks_uri: "nowhere" };
  await ask("GET", "/api/oidc/start");
  await told("after a provider whose keys are nowhere");
  how.says = {};

  // Someone who does not come from a sign-in of this browser. The provider is not asked.
  await ask("GET", "/api/oidc/callback");
  await ask("GET", `/api/oidc/callback?${good}`);
  await ask("GET", `/api/oidc/callback?${good}`, { cookie: "lonely_wiki_sign_in=s.n" });
  await ask("GET", `/api/oidc/callback?${good}`, { cookie: "lonely_wiki_sign_in=s..v" });
  await ask("GET", "/api/oidc/callback?code=good&state=", { cookie: "lonely_wiki_sign_in=.n.v" });
  await back("code=good&state=x");
  await back("code=good");
  await back("code=good&state=x&state=s");
  await back("code=good&STATE=s");

  // The provider did not sign the person in.
  await back("state=s&error=access_denied");
  await back("state=s&error=access_denied&error_description=The+person+said+no%2C+twice%3B+%C3%A9");
  await back("state=s&error_description=&error=access_denied");
  await back("state=s");
  await back("state=s&code=");
  await back(`state=s&error_description=${"long%20".repeat(200)}`);
  await back(`state=s&error=${encodeURIComponent("a line\nand another; with a \"quote\", a comma and 🎉")}`);
  await ask("GET", "/api/oidc/callback?state=s&error=over+https", { cookie: kept, headers: { "x-forwarded-proto": "https" } });

  // The provider refuses the code, or answers something that is not a token.
  await back("code=bad&state=s");
  await back("code=good&state=s", { cookie: "lonely_wiki_sign_in=s.n.another" });
  for (const [code, answer] of [[400, { error: "invalid_grant" }], [200, {}], [200, "<html>"], [200, "null"], [200, { id_token: 5 }], [200, { id_token: "" }], [200, { id_token: "a.b.c" }], [200, { id_token: "abc" }], [500, { id_token: "a.b.c" }], ["moved", null]]) {
    Object.assign(how, { code, answer });
    await back(good);
  }
  Object.assign(how, { code: 200, answer: null });

  // The keys of the provider are not there yet: the token is a good one, and nobody can tell.
  for (const keys of [500, "moved", "<html>", "{\"keys\":5}"]) {
    how.keys = keys;
    await back(good);
  }
  how.keys = 200;

  // A token that is not for this sign-in, this wiki or this provider, that does not hold now,
  // or that no key of the provider signed. The first one reads the keys, which are kept.
  const refused = [
    { nonce: "another" }, { nonce: undefined }, { claims: { ...how.claims, aud: "another wiki" } }, { claims: { ...how.claims, aud: ["another wiki"] } },
    { claims: { ...how.claims, iss: "http://elsewhere.test" } }, { claims: { ...how.claims, iss: `${env.OIDC_ISSUER}` } }, { claims: { ...how.claims, sub: undefined } },
    { lasts: -31 }, { from: 31 + 300, claims: { ...how.claims, nbf: Math.floor(Date.now() / 1000) + 331 } }, { claims: { ...how.claims, exp: "tomorrow" } }, { claims: { ...how.claims, iat: undefined } },
    { key: stranger }, { alg: "none", kid: undefined }, { alg: "HS256", kid: undefined }, { alg: "PS256" }, { kid: "gone" }, { kid: "curve" }, { kid: undefined }, { alg: "ES256", kid: "rsa" },
    { header: { crit: ["exp"] } }, { header: { b64: false, crit: ["b64"] } },
  ];
  for (const change of refused) {
    const before = { ...how };
    Object.assign(how, change);
    await back(good);
    Object.assign(how, before);
  }

  // A token that holds, of someone that the owner did not name. The installation gives a role
  // to everyone, and only to an email that the provider confirms.
  how.claims = { sub: "1", email: " Eva@Example.com ", name: "  Eva  " };
  await back(good);
  how.claims = { sub: "1", email: "eva@example.com", email_verified: false, name: "Eva" };
  await back(good);
  how.claims = { sub: "1", email: "eva@example.com", email_verified: "true", name: "Eva" };
  await back(good);
  how.claims = { sub: "1", email_verified: true, name: "Eva" };
  await back(good);
  await ask("GET", "/api/access", { cookie: owner });
  how.claims = { sub: "1", email: " Eva@Example.com ", email_verified: true, name: "  Eva  ", preferred_username: "eva" };
  const eva = (await back(good)).cookie;
  await ask("GET", "/api/people", { cookie: eva });
  await ask("GET", "/api/access", { cookie: owner });
  // The same identity again, with another email and another name, or with no email that the
  // provider confirms: it is the same person.
  how.claims = { sub: "1", email: "new@example.com", email_verified: true, name: "Another name" };
  await back(good);
  how.claims = { sub: "1" };
  await back(good);
  // What is kept of a sign-in is its three first parts, and the first state that comes back.
  await ask("GET", `/api/oidc/callback?${good}`, { cookie: "lonely_wiki_sign_in=s.n.v.more" });
  await back("code=good&state=s&state=x");
  // Other identities: a name from `preferred_username`, no name, a subject that is a number,
  // each algorithm that the provider publishes a key for, a token that ended less than thirty
  // seconds ago, and an email that another identity has.
  how.claims = { sub: "2", email: "bia@example.com", email_verified: true, name: "   ", preferred_username: " bia " };
  await back(good);
  how.claims = { sub: 3, email: "leo@example.com", email_verified: true, name: 5 };
  await back(good);
  Object.assign(how, { alg: "ES256", kid: "curve", claims: { sub: "4", email: "ana@example.com", email_verified: true, name: "Ana", aud: [CLIENT, "another"] } });
  await back(good);
  Object.assign(how, { alg: "EdDSA", kid: "edwards", claims: { sub: "5", email: "rui@example.com", email_verified: true, name: "Rui" }, lasts: -20 });
  await back(good);
  Object.assign(how, { alg: "PS256", kid: "other", key: other, lasts: 300, claims: { sub: "6", email: "gil@example.com", email_verified: true, name: "Gil" } });
  await back(good);
  how.claims = { sub: "9", email: "eva@example.com", email_verified: true, name: "Eva too" };
  await back(good);
  Object.assign(how, { alg: "RS256", kid: "rsa", key: undefined });

  // Someone that the owner named by their email is found by it, with the role and the name
  // that the owner gave.
  await ask("POST", "/api/access", { cookie: owner, body: { name: "Caio Lima", kind: "person", role: "editor", email: "Caio@Example.com" } });
  how.claims = { sub: "7", email: "caio@example.com", name: "C" };
  await back(good);
  how.claims = { sub: "7", email: "caio@example.com", email_verified: true, name: "C" };
  const caio = (await back(good, { headers: { "x-forwarded-proto": "https" } })).cookie;
  await ask("GET", "/api/people", { cookie: caio });

  // A session ends on signing out. A revoked access does not come back, with or without a role for everyone.
  await ask("DELETE", "/api/session", { cookie: caio });
  await ask("GET", "/api/people", { cookie: caio });
  const access = await ask("GET", "/api/access", { cookie: owner });
  await ask("DELETE", `/api/access/${access.json.principals.find((one) => one.name === "Caio Lima").id}`, { cookie: owner });
  await back(good);
  await ask("GET", "/api/access", { cookie: owner });

  // One sign-in the whole way, as a browser does it.
  for (const headers of [{}, { "x-forwarded-proto": "https" }]) {
    const start = await fetch(`${base}/api/oidc/start`, { redirect: "manual", headers });
    const address = new URL(start.headers.get("location") ?? "http://nowhere.test");
    const [state, nonce, challenge] = ["state", "nonce", "code_challenge"].map((name) => address.searchParams.get(name));
    for (const name of ["state", "nonce", "code_challenge"]) address.searchParams.set(name, shape(address.searchParams.get(name)));
    // The address of the wiki is there with its port, which is another at each run.
    address.searchParams.set("redirect_uri", (address.searchParams.get("redirect_uri") ?? "").replace(/:\d+\//, ":<port>/"));
    const cookies = start.headers.getSetCookie();
    const shown = cookies.map((one) => one.replace(/^(lonely_wiki_sign_in=)([^;]*)/, (_, name, value) => `${name}${value.split(".").map(shape).join(".")}`));
    await ask("GET", "/health", { note: `the start said ${start.status} ${JSON.stringify(await start.text())} location: ${address.href} type: ${start.headers.get("content-type")} set-cookie: ${JSON.stringify(shown)}` });
    await told("to start");
    Object.assign(how, { nonce, challenge, claims: { sub: "8", email: "whole@example.com", email_verified: true, name: "Whole Way" } });
    const cookie = cookies.map((one) => one.split(";")[0]).join("; ");
    // A verifier that is not the one of this sign-in proves nothing.
    const wrong = await fetch(`${base}/api/oidc/callback?code=good&state=${state}`, { redirect: "manual", headers: { ...headers, cookie: cookie.replace(/[^.]+$/, "another-verifier") } });
    await ask("GET", "/health", { note: `another verifier came back to ${wrong.status} ${wrong.headers.get("location")} set-cookie: ${JSON.stringify(wrong.headers.getSetCookie())}` });
    await told("for another verifier");
    const came = await fetch(`${base}/api/oidc/callback?code=good&state=${state}`, { redirect: "manual", headers: { ...headers, cookie } });
    await ask("GET", "/health", { note: `the person came back to ${came.status} ${JSON.stringify(await came.text())} location: ${came.headers.get("location")} set-cookie: ${JSON.stringify(came.headers.getSetCookie())}` });
    await told("to come back");
    const session = came.headers.getSetCookie().map((one) => one.split(";")[0]).filter((one) => !one.endsWith("=")).join("; ");
    await ask("GET", "/api/people", { cookie: session });
    Object.assign(how, { nonce: "n", challenge: null });
  }
  await ask("GET", "/api/access", { cookie: owner });
}
