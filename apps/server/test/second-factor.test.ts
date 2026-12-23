// The second factor: the codes of RFC 6238, and what the wiki asks of whoever signs in with a
// password once an authenticator app is tied to the account.
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../src/app.ts";
import { type Db, openDb } from "../src/db.ts";
import { Mail, type Message } from "../src/mail.ts";
import { Principals } from "../src/principals.ts";
import { base32, fromBase32, hotp, otpauth, qr, totp } from "../src/second-factor.ts";
import { Stories } from "../src/stories.ts";
import { Wiki } from "../src/wiki.ts";

describe("base32, as in RFC 4648", () => {
  // Section 10 of the RFC. The secret of an app is written without the `=` that pads it.
  const vectors = [["", ""], ["f", "MY======"], ["fo", "MZXQ===="], ["foo", "MZXW6==="], ["foob", "MZXW6YQ="], ["fooba", "MZXW6YTB"], ["foobar", "MZXW6YTBOI======"]] as const;

  it("writes the vectors of the RFC, without the padding", () => {
    for (const [text, encoded] of vectors) expect(base32(Buffer.from(text))).toBe(encoded.replace(/=+$/, ""));
  });

  it("reads them back, with or without padding, spaces and small letters", () => {
    for (const [text, encoded] of vectors) {
      expect(fromBase32(encoded).toString()).toBe(text);
      expect(fromBase32(encoded.replace(/=+$/, "").toLowerCase()).toString()).toBe(text);
    }
    expect(fromBase32("mzxw 6ytb oi").toString()).toBe("foobar");
    expect(() => fromBase32("MZXW1")).toThrow(/base32/);
  });
});

describe("the codes", () => {
  const secret = Buffer.from("12345678901234567890");

  it("are those of RFC 4226, appendix D", () => {
    const expected = ["755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583", "399871", "520489"];
    expect(expected.map((_, counter) => hotp(secret, counter))).toEqual(expected);
  });

  it("are those of RFC 6238, appendix B, for SHA-1", () => {
    const vectors = [[59, "94287082"], [1111111109, "07081804"], [1111111111, "14050471"], [1234567890, "89005924"], [2000000000, "69279037"], [20000000000, "65353130"]] as const;
    for (const [seconds, code] of vectors) {
      expect(totp(secret, seconds * 1000, 8)).toBe(code);
      // Six digits are the last six of the eight.
      expect(totp(secret, seconds * 1000)).toBe(code.slice(2));
    }
  });

  it("change every 30 seconds", () => {
    expect(totp(secret, 0)).toBe(totp(secret, 29_999));
    expect(totp(secret, 30_000)).not.toBe(totp(secret, 29_999));
  });

  it("go to an app as an address that says the wiki, the person and the parameters", () => {
    const address = new URL(otpauth(secret, "bia@x.test", "wiki.example.com"));
    expect(address.protocol).toBe("otpauth:");
    expect(address.host).toBe("totp");
    expect(decodeURIComponent(address.pathname)).toBe("/wiki.example.com:bia@x.test");
    expect(Object.fromEntries(address.searchParams)).toEqual({ secret: "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", issuer: "wiki.example.com", algorithm: "SHA1", digits: "6", period: "30" });
  });

  it("are drawn as a square of dark and light modules, with the three corners of a QR code", () => {
    const rows = qr(otpauth(secret, "bia@x.test", "wiki.example.com"));
    expect(rows.length).toBeGreaterThanOrEqual(21);
    for (const row of rows) expect(row).toMatch(new RegExp(`^[01]{${rows.length}}$`));
    const finder = ["1111111", "1000001", "1011101", "1011101", "1011101", "1000001", "1111111"];
    expect(rows.slice(0, 7).map((row) => row.slice(0, 7))).toEqual(finder);
    expect(rows.slice(0, 7).map((row) => row.slice(-7))).toEqual(finder);
    expect(rows.slice(-7).map((row) => row.slice(0, 7))).toEqual(finder);
  });
});

const base = "http://wiki.test";
const good = "correct horse battery";
/** A moment in the middle of a step, so that a test decides when the step changes. */
const START = 1_800_000_015_000;
const STEP = 30_000;
let db: Db;
let app: ReturnType<typeof createApp>;
let principals: Principals;
let now: number;
let sent: Message[];

beforeEach(async () => {
  db = await openDb({});
  now = START;
  sent = [];
  principals = new Principals(db, () => now);
  const mail = new Mail(db, principals, { address: base, wait: 0, send: async (message) => void sent.push(message) });
  app = createApp({ wiki: new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-test-")) })), principals, web: "/nowhere", mail });
});

const ask = (method: string, path: string, cookie = "", body?: unknown, headers: Record<string, string> = {}) =>
  app.request(base + path, { method, headers: { ...headers, ...(cookie ? { cookie } : {}), ...(method === "GET" ? {} : { "content-type": "application/json" }) }, ...(method === "GET" ? {} : { body: JSON.stringify(body ?? {}) }) });
/** The cookies that an answer sets, as a browser would send them back. One that is deleted is left out. */
const cookiesOf = (response: Response) => response.headers.getSetCookie().map((one) => one.split(";")[0] ?? "").filter((one) => !one.endsWith("=")).join("; ");
const enter = async (body: unknown, cookie = "", path = "/api/session") => {
  const response = await ask("POST", path, cookie, body);
  return { status: response.status, cookie: cookiesOf(response), body: await response.json() };
};
const me = async (cookie: string) => (await ask("GET", "/api/me", cookie)).json();

/** A person with a password, signed in. */
async function person(name = "Bia Reis", email = "bia@x.test") {
  const { principal, token } = await principals.create({ name, kind: "person", role: "editor", email });
  const first = (await enter({ token })).cookie;
  const chosen = await ask("POST", "/api/account", first, { password: good });
  return { id: principal.id, email, cookie: cookiesOf(chosen) };
}

/** The same person with the second factor on: the secret of the app and the recovery codes. */
async function withFactor(name?: string, email?: string) {
  const bia = await person(name, email);
  const started = await (await ask("POST", "/api/account/second-factor/start", bia.cookie, { current: good })).json();
  const secret = fromBase32(started.secret);
  const confirmed = await ask("POST", "/api/account/second-factor/confirm", bia.cookie, { code: totp(secret, now) });
  expect(confirmed.status).toBe(200);
  const { recovery_codes: codes } = (await confirmed.json()) as { recovery_codes: string[] };
  // The code that confirmed is spent, so the tests start at the step after it.
  now += STEP;
  return { ...bia, secret, codes };
}

/** The password, then the ticket that waits for the code. */
async function password(email = "bia@x.test") {
  const first = await enter({ email, password: good });
  expect(first.status).toBe(202);
  return first.cookie;
}
const code = (ticket: string, value: string) => enter({ code: value }, ticket, "/api/session/code");

describe("turning the second factor on", () => {
  it("asks for the password, shows the secret, and waits for a code of the app", async () => {
    const bia = await person();
    expect(await me(bia.cookie)).toMatchObject({ has_password: true, second_factor: false, recovery_codes: 0 });
    expect((await ask("POST", "/api/account/second-factor/start", bia.cookie, { current: "not the password" })).status).toBe(403);
    const response = await ask("POST", "/api/account/second-factor/start", bia.cookie, { current: good });
    expect(response.status).toBe(200);
    const started = await response.json();
    expect(started.secret).toMatch(/^[A-Z2-7]{32}$/);
    expect(started.uri).toBe(otpauth(fromBase32(started.secret), "bia@x.test", "wiki.test"));
    expect(started.qr).toEqual(qr(started.uri));
    // Nothing is on yet: the app may not have read the secret.
    expect((await me(bia.cookie)).second_factor).toBe(false);
    expect((await enter({ email: "bia@x.test", password: good })).status).toBe(200);

    const secret = fromBase32(started.secret);
    const wrong = await ask("POST", "/api/account/second-factor/confirm", bia.cookie, { code: totp(secret, now + 10 * STEP) });
    expect(wrong.status).toBe(403);
    expect((await wrong.json()).error).toMatch(/code is wrong/);
    expect((await me(bia.cookie)).second_factor).toBe(false);

    const confirmed = await ask("POST", "/api/account/second-factor/confirm", bia.cookie, { code: ` ${totp(secret, now)} ` });
    expect(confirmed.status).toBe(200);
    const { recovery_codes: codes } = await confirmed.json();
    expect(codes).toHaveLength(10);
    expect(new Set(codes).size).toBe(10);
    for (const one of codes) expect(one).toMatch(/^[0-9a-hjkmnp-tv-z]{4}-[0-9a-hjkmnp-tv-z]{4}-[0-9a-hjkmnp-tv-z]{4}$/);
    expect(await me(bia.cookie)).toMatchObject({ second_factor: true, recovery_codes: 10 });
    // The session that turned it on goes on.
    expect((await ask("GET", "/api/documents", bia.cookie)).status).toBe(200);
  });

  it("keeps the recovery codes as fingerprints", async () => {
    const bia = await withFactor();
    const kept = JSON.stringify(await db.query("select * from recovery_codes"));
    for (const one of bia.codes) {
      expect(kept).not.toContain(one);
      expect(kept).not.toContain(one.replaceAll("-", ""));
    }
    expect(await db.query("select count(*)::int as count from recovery_codes where principal_id = $1", [bia.id])).toEqual([{ count: 10 }]);
  });

  it("is for a person with a password, and is not started twice", async () => {
    const { token } = await principals.create({ name: "Leo", kind: "person", role: "reader", email: "leo@x.test" });
    const leo = (await enter({ token })).cookie;
    const refused = await ask("POST", "/api/account/second-factor/start", leo, { current: "" });
    expect(refused.status).toBe(409);
    expect((await refused.json()).error).toMatch(/Choose a password first/);
    expect((await ask("POST", "/api/account/second-factor/confirm", leo, { code: "123456" })).status).toBe(409);
    const bot = await principals.create({ name: "bot", kind: "agent", role: "proposer" });
    expect((await ask("POST", "/api/account/second-factor/start", "", { current: "" }, { authorization: `Bearer ${bot.token}` })).status).toBe(403);
    expect((await ask("POST", "/api/account/second-factor/start", "", { current: good })).status).toBe(401);

    const bia = await withFactor();
    expect((await ask("POST", "/api/account/second-factor/start", bia.cookie, { current: good })).status).toBe(409);
  });

  it("starts again with a new secret, and the one before confirms nothing", async () => {
    const bia = await person();
    const start = async () => fromBase32((await (await ask("POST", "/api/account/second-factor/start", bia.cookie, { current: good })).json()).secret);
    const [first, second] = [await start(), await start()];
    expect(first.equals(second)).toBe(false);
    expect((await ask("POST", "/api/account/second-factor/confirm", bia.cookie, { code: totp(first, now) })).status).toBe(403);
    expect((await ask("POST", "/api/account/second-factor/confirm", bia.cookie, { code: totp(second, now) })).status).toBe(200);
  });

  it("gives the key an hour to be confirmed", async () => {
    const bia = await person();
    const started = await (await ask("POST", "/api/account/second-factor/start", bia.cookie, { current: good })).json();
    await db.query("update second_factors set started_at = now() - interval '61 minutes'");
    const late = await ask("POST", "/api/account/second-factor/confirm", bia.cookie, { code: totp(fromBase32(started.secret), now) });
    expect(late.status).toBe(409);
    expect((await late.json()).error).toBe("No key waits for a code, or it waited for more than an hour. Start turning the second factor on again.");
    expect((await me(bia.cookie)).second_factor).toBe(false);
    // Starting again gives another hour.
    const again = await (await ask("POST", "/api/account/second-factor/start", bia.cookie, { current: good })).json();
    expect((await ask("POST", "/api/account/second-factor/confirm", bia.cookie, { code: totp(fromBase32(again.secret), now) })).status).toBe(200);
  });
});

describe("signing in with the second factor on", () => {
  it("gives no session before the code is right", async () => {
    const bia = await withFactor();
    const first = await enter({ email: "bia@x.test", password: good });
    expect(first.status).toBe(202);
    expect(first.body).toEqual({ second_factor: true });
    // What the browser holds is a ticket for the code and nothing else.
    expect(first.cookie).toMatch(/^lonely_wiki_code=lwt_/);
    const ticket = first.cookie.split("=")[1] as string;
    for (const response of [
      await ask("GET", "/api/me", first.cookie), await ask("GET", "/api/me", `lonely_wiki=${ticket}`),
      await ask("GET", "/api/me", "", undefined, { authorization: `Bearer ${ticket}` }), await ask("GET", "/api/documents", `lonely_wiki=${ticket}`),
      await ask("POST", "/mcp", "", {}, { authorization: `Bearer ${ticket}` }),
    ]) expect(response.status).toBe(401);
    const before = await db.query<{ count: number }>("select count(*)::int as count from sessions where principal_id = $1", [bia.id]);
    // Only the fingerprint of the ticket is kept.
    expect(JSON.stringify(await db.query("select * from tickets"))).not.toContain(ticket);

    const wrong = await code(first.cookie, totp(bia.secret, now + 10 * STEP));
    expect(wrong.status).toBe(401);
    expect(wrong.body.error).toBe("This code is wrong. Type the six digits that the app shows now, or one of your recovery codes.");
    expect(wrong.cookie).toBe("");
    expect(await db.query("select count(*)::int as count from sessions where principal_id = $1", [bia.id])).toEqual(before);

    const right = await code(first.cookie, totp(bia.secret, now));
    expect(right.status).toBe(200);
    expect(right.body).toMatchObject({ name: "Bia Reis", role: "editor" });
    expect(right.cookie).toMatch(/^lonely_wiki=lw_/);
    expect(await me(right.cookie)).toMatchObject({ name: "Bia Reis", second_factor: true });
    // The ticket is spent with the code.
    expect((await code(first.cookie, totp(bia.secret, now + STEP))).status).toBe(401);
  });

  it("never accepts a code twice", async () => {
    const bia = await withFactor();
    const value = totp(bia.secret, now);
    expect((await code(await password(), value)).status).toBe(200);
    const again = await code(await password(), value);
    expect(again.status).toBe(401);
    expect(again.body.error).toBe("This code was used already. Wait for the app to show the next one.");
    // Nor one of a step before the last that was used.
    expect((await code(await password(), totp(bia.secret, now - STEP))).status).toBe(401);
    now += STEP;
    expect((await code(await password(), totp(bia.secret, now))).status).toBe(200);
  });

  it("accepts the step before and the step after, since clocks drift", async () => {
    const bia = await withFactor();
    now += 10 * STEP;
    expect((await code(await password(), totp(bia.secret, now - 2 * STEP))).status).toBe(401);
    expect((await code(await password(), totp(bia.secret, now + 2 * STEP))).status).toBe(401);
    expect((await code(await password(), totp(bia.secret, now - STEP))).status).toBe(200);
    expect((await code(await password(), totp(bia.secret, now + STEP))).status).toBe(200);
    // The step in the middle is older than the last one used.
    expect((await code(await password(), totp(bia.secret, now))).status).toBe(401);
  });

  it("accepts a recovery code once, however it is typed", async () => {
    const bia = await withFactor();
    const [first = "", second = ""] = bia.codes;
    const entered = await code(await password(), ` ${first.toUpperCase().replaceAll("-", " ")} `);
    expect(entered.status).toBe(200);
    expect(await me(entered.cookie)).toMatchObject({ second_factor: true, recovery_codes: 9 });
    const again = await code(await password(), first);
    expect(again.status).toBe(401);
    expect(again.body.error).toMatch(/code is wrong/);
    expect((await code(await password(), second)).status).toBe(200);
    expect((await me(entered.cookie)).recovery_codes).toBe(8);
    // A recovery code of someone else opens nothing.
    const leo = await withFactor("Leo", "leo@x.test");
    expect((await code(await password(), leo.codes[0] ?? "")).status).toBe(401);
  });

  it("slows wrong codes as it slows wrong passwords", async () => {
    const bia = await withFactor();
    const ticket = await password();
    for (let i = 0; i < 10; i++) expect((await code(ticket, "000000")).status).toBe(401);
    const stopped = await code(ticket, totp(bia.secret, now));
    expect(stopped.status).toBe(429);
    expect(stopped.body.error).toBe("Too many wrong codes for this account. Try again in 15 minutes.");
    // A new ticket does not start the count again, and a recovery code waits too.
    expect((await code(await password(), bia.codes[0] ?? "")).status).toBe(429);
    // An open session goes on, and after the quarter of an hour the person signs in.
    expect((await ask("GET", "/api/me", bia.cookie)).status).toBe(200);
    now += 15 * 60_000 + STEP;
    expect((await code(await password(), totp(bia.secret, now))).status).toBe(200);
  });

  it("gives the ticket five minutes, and only to the code", async () => {
    const bia = await withFactor();
    const ticket = await password();
    const [row] = await db.query<{ seconds: number }>("select extract(epoch from expires_at - now())::int as seconds from tickets");
    expect(row?.seconds).toBeGreaterThan(290);
    expect(row?.seconds).toBeLessThanOrEqual(300);
    await db.query("update tickets set expires_at = now() - interval '1 second'");
    const late = await code(ticket, totp(bia.secret, now));
    expect(late.status).toBe(401);
    expect(late.body.error).toBe("The sign-in took too long. Start again with your email and password.");
    expect((await code("", totp(bia.secret, now))).status).toBe(401);
    expect((await code("lonely_wiki_code=lwt_invented", totp(bia.secret, now))).status).toBe(401);
    // A session is not a ticket either.
    expect((await code(bia.cookie.replace("lonely_wiki=", "lonely_wiki_code="), totp(bia.secret, now))).status).toBe(401);
  });

  it("ends the ticket when the password changes", async () => {
    const bia = await withFactor();
    const ticket = await password();
    expect((await ask("POST", "/api/account", bia.cookie, { current: good, password: "another long password" })).status).toBe(200);
    expect((await code(ticket, totp(bia.secret, now))).status).toBe(401);
  });

  it("asks no code of whoever comes from the identity provider, nor of someone without the factor", async () => {
    const bia = await withFactor();
    const session = await principals.signIn({ subject: "provider|1", email: "bia@x.test", name: "Bia Reis" });
    expect(await me(`lonely_wiki=${session}`)).toMatchObject({ name: "Bia Reis", second_factor: true });
    expect(bia.id).toBeGreaterThan(0);
    await person("Leo", "leo@x.test");
    expect((await enter({ email: "leo@x.test", password: good })).status).toBe(200);
  });
});

describe("the address for a forgotten password, with the second factor on", () => {
  const forgot = async () => {
    await ask("POST", "/api/forgot", "", { email: "bia@x.test" });
    return /sign-in#(lw_\S+)/.exec(sent.at(-1)?.text ?? "")?.[1] as string;
  };

  it("still asks for the code, and changes nothing until it is right", async () => {
    const bia = await withFactor();
    const first = await enter({ token: await forgot() });
    expect(first.status).toBe(202);
    expect(first.body).toEqual({ second_factor: true });
    expect(first.cookie).toMatch(/^lonely_wiki_code=lwt_/);
    // Whoever only reads the email of the person ends nothing: the session and the password go on.
    expect((await ask("GET", "/api/me", bia.cookie)).status).toBe(200);
    expect((await code(first.cookie, "000000")).status).toBe(401);
    expect((await code(await password(), totp(bia.secret, now))).status).toBe(200);

    now += STEP;
    const second = await enter({ token: await forgot() });
    const inside = await code(second.cookie, totp(bia.secret, now));
    expect(inside.status).toBe(200);
    // Now it is the person: the password is forgotten and the other sessions end.
    expect(await me(inside.cookie)).toMatchObject({ name: "Bia Reis", has_password: false, second_factor: true });
    expect((await ask("GET", "/api/me", bia.cookie)).status).toBe(401);
    expect((await enter({ email: "bia@x.test", password: good })).status).toBe(401);
    // The new password is chosen without the old one, and the factor stays on.
    const chosen = await ask("POST", "/api/account", inside.cookie, { password: "another long password" });
    expect(chosen.status).toBe(200);
    expect((await enter({ email: "bia@x.test", password: "another long password" })).status).toBe(202);
  });

  it("works once, and takes a recovery code", async () => {
    const bia = await withFactor();
    const token = await forgot();
    const first = await enter({ token });
    expect((await enter({ token })).status).toBe(401);
    expect((await code(first.cookie, bia.codes[3] ?? "")).status).toBe(200);
  });
});

describe("turning the second factor off", () => {
  it("asks for the password and a code", async () => {
    const bia = await withFactor();
    const off = (body: unknown) => ask("POST", "/api/account/second-factor/off", bia.cookie, body);
    expect((await off({ current: "not the password", code: totp(bia.secret, now) })).status).toBe(403);
    const wrong = await off({ current: good, code: "000000" });
    expect(wrong.status).toBe(403);
    expect((await wrong.json()).error).toMatch(/code is wrong/);
    expect((await me(bia.cookie)).second_factor).toBe(true);
    expect((await off({ current: good, code: totp(bia.secret, now) })).status).toBe(200);
    expect(await me(bia.cookie)).toMatchObject({ second_factor: false, recovery_codes: 0 });
    expect(await db.query("select 1 from recovery_codes")).toEqual([]);
    expect(await db.query("select 1 from second_factors")).toEqual([]);
    expect((await enter({ email: "bia@x.test", password: good })).status).toBe(200);
    expect((await off({ current: good, code: "000000" })).status).toBe(409);
  });

  it("takes a recovery code, for someone who lost the phone", async () => {
    const bia = await withFactor();
    expect((await ask("POST", "/api/account/second-factor/off", bia.cookie, { current: good, code: bia.codes[9] })).status).toBe(200);
    expect((await me(bia.cookie)).second_factor).toBe(false);
  });

  it("ends a ticket that waited for a code", async () => {
    const bia = await withFactor();
    const ticket = await password();
    await ask("POST", "/api/account/second-factor/off", bia.cookie, { current: good, code: totp(bia.secret, now) });
    expect((await code(ticket, bia.codes[0] ?? "")).status).toBe(401);
  });

  it("is what the owner does by resetting the password", async () => {
    const owner = (await enter({ token: (await principals.ownerToken(false)) as string })).cookie;
    const bia = await withFactor();
    const listed = async () => (await (await ask("GET", "/api/access", owner)).json()).principals.map((one: { name: string; second_factor: boolean }) => [one.name, one.second_factor]);
    expect(await listed()).toEqual([["owner", false], ["Bia Reis", true]]);
    const ticket = await password();
    const { token } = await (await ask("POST", `/api/access/${bia.id}/renew`, owner)).json();
    expect(await listed()).toEqual([["owner", false], ["Bia Reis", false]]);
    expect((await code(ticket, totp(bia.secret, now))).status).toBe(401);
    // The new address signs in without a code, and so does the password chosen after it.
    const back = await enter({ token });
    expect(back.status).toBe(200);
    expect(await me(back.cookie)).toMatchObject({ second_factor: false, recovery_codes: 0 });
    await ask("POST", "/api/account", back.cookie, { password: good });
    expect((await enter({ email: "bia@x.test", password: good })).status).toBe(200);
    expect(await db.query("select 1 from recovery_codes")).toEqual([]);
  });

  it("is what the server command does for the owner", async () => {
    const first = (await enter({ token: (await principals.ownerToken(false)) as string })).cookie;
    const chosen = cookiesOf(await ask("POST", "/api/account", first, { email: "ana@x.test", password: good }));
    const started = await (await ask("POST", "/api/account/second-factor/start", chosen, { current: good })).json();
    expect((await ask("POST", "/api/account/second-factor/confirm", chosen, { code: totp(fromBase32(started.secret), now) })).status).toBe(200);
    expect((await enter({ email: "ana@x.test", password: good })).status).toBe(202);
    const fresh = (await principals.ownerToken(true)) as string;
    const back = await enter({ token: fresh });
    expect(back.status).toBe(200);
    expect(await me(back.cookie)).toMatchObject({ role: "owner", has_password: false, second_factor: false });
  });
});

describe("new recovery codes", () => {
  it("ask for a code, and end the old ones", async () => {
    const bia = await withFactor();
    const again = (value: string) => ask("POST", "/api/account/second-factor/recovery-codes", bia.cookie, { code: value });
    expect((await again("000000")).status).toBe(403);
    const made = await again(totp(bia.secret, now));
    expect(made.status).toBe(200);
    const { recovery_codes: fresh } = (await made.json()) as { recovery_codes: string[] };
    expect(fresh).toHaveLength(10);
    expect(fresh.some((one) => bia.codes.includes(one))).toBe(false);
    expect(await me(bia.cookie)).toMatchObject({ second_factor: true, recovery_codes: 10 });
    expect((await code(await password(), bia.codes[0] ?? "")).status).toBe(401);
    expect((await code(await password(), fresh[0] ?? "")).status).toBe(200);
    // One of the codes that are left makes the next ten.
    expect((await again(fresh[1] ?? "")).status).toBe(200);
    expect((await again(fresh[2] ?? "")).status).toBe(403);
  });

  it("are for someone who has the factor on", async () => {
    const bia = await person();
    expect((await ask("POST", "/api/account/second-factor/recovery-codes", bia.cookie, { code: "000000" })).status).toBe(409);
  });
});

describe("who has the second factor", () => {
  it("is said to the owner, and never the secret", async () => {
    const owner = (await enter({ token: (await principals.ownerToken(false)) as string })).cookie;
    const bia = await withFactor();
    await person("Leo", "leo@x.test");
    await principals.create({ name: "bot", kind: "agent", role: "proposer" });
    const answer = await (await ask("GET", "/api/access", owner)).text();
    expect(JSON.parse(answer).principals.map((one: { name: string; second_factor: boolean }) => [one.name, one.second_factor]))
      .toEqual([["owner", false], ["Bia Reis", true], ["Leo", false], ["bot", false]]);
    expect(answer).not.toContain(base32(bia.secret));
    expect(JSON.stringify(await me(bia.cookie))).not.toContain(base32(bia.secret));
    // A secret that no code confirmed is not a factor.
    const leo = (await enter({ email: "leo@x.test", password: good })).cookie;
    await ask("POST", "/api/account/second-factor/start", leo, { current: good });
    expect((await me(leo)).second_factor).toBe(false);
    expect(JSON.parse(await (await ask("GET", "/api/access", owner)).text()).principals[2]).toMatchObject({ name: "Leo", second_factor: false });
  });

  it("is false for a visitor", async () => {
    await principals.setPublic(true);
    expect(await me("")).toMatchObject({ visitor: true, second_factor: false, recovery_codes: 0 });
  });
});
