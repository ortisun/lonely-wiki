// Passwords, kept as scrypt fingerprints, and the brake on guessing them.
import { type ScryptOptions, randomBytes, scrypt, timingSafeEqual } from "node:crypto";

import { WikiError } from "./errors.ts";

/** One of the settings that OWASP recommends for scrypt: 16 MiB of memory for each try. */
const COST = { N: 16384, r: 8, p: 5 };
const LENGTH = 32;
export const SHORTEST = 12;
/** More than this at once is nobody signing in, and each one costs the server real work. */
const MOST_AT_ONCE = 16;
let running = 0;

async function derive(password: string, salt: Buffer, options: ScryptOptions): Promise<Buffer> {
  if (running >= MOST_AT_ONCE) throw new WikiError(429, "Too many people are signing in. Try again in a moment.");
  running++;
  try {
    return await new Promise((resolve, reject) => scrypt(password.normalize("NFKC"), salt, LENGTH, options, (error, key) => (error ? reject(error) : resolve(key))));
  } finally {
    running--;
  }
}

/** The settings travel with the fingerprint, so a later version can raise them. */
export async function fingerprint(password: string): Promise<string> {
  if (password.length < SHORTEST || password.length > 200) throw new WikiError(400, `The password needs ${SHORTEST} to 200 characters. A few words in a row are easy to remember.`);
  const salt = randomBytes(16);
  const key = await derive(password, salt, COST);
  return ["scrypt", COST.N, COST.r, COST.p, salt.toString("base64url"), key.toString("base64url")].join("$");
}

const NOBODY = ["scrypt", COST.N, COST.r, COST.p, Buffer.alloc(16).toString("base64url"), Buffer.alloc(LENGTH).toString("base64url")].join("$");

/** Without a fingerprint it works as long and says no, so the time does not tell who has an access. */
export async function matches(password: string, kept: string | null | undefined): Promise<boolean> {
  const [, N, r, p, salt = "", key = ""] = (kept ?? NOBODY).split("$");
  const found = await derive(password.slice(0, 200), Buffer.from(salt, "base64url"), { N: Number(N), r: Number(r), p: Number(p) });
  return timingSafeEqual(found, Buffer.from(key, "base64url")) && Boolean(kept);
}

/**
 * After ten wrong passwords for an email, the next ones wait for the quarter of an hour to end.
 * It counts by email, which works behind any proxy. An open session and an access token keep
 * working, so nobody locks another person out of the wiki.
 */
export class Brake {
  private readonly wrong = new Map<string, { count: number; until: number }>();
  private readonly most: number;
  private readonly now: () => number;
  private readonly said: string;

  /** `said` is what the refusal says was tried too often, for a brake that is not on passwords. */
  constructor(most = 10, now: () => number = Date.now, said = "Too many wrong passwords for this email.") {
    this.most = most;
    this.now = now;
    this.said = said;
  }

  /** Count a try before it is checked, so that many at the same time count too. */
  take(key: string): void {
    const time = this.now();
    if (this.wrong.size > 10_000) for (const [one, { until }] of this.wrong) if (until < time) this.wrong.delete(one);
    const kept = this.wrong.get(key);
    const entry = kept && kept.until > time ? kept : { count: 0, until: time + 15 * 60_000 };
    if (entry.count >= this.most) {
      throw new WikiError(429, `${this.said} Try again in ${Math.ceil((entry.until - time) / 60_000)} minutes.`);
    }
    entry.count++;
    this.wrong.set(key, entry);
  }

  forget(key: string): void {
    this.wrong.delete(key);
  }
}
