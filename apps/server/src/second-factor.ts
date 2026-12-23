// The second factor of a person who signs in with a password: the codes that an authenticator
// app shows (TOTP, RFC 6238), the address that ties the app to the account, and the recovery
// codes for when the phone is lost. Nothing here reads the database: `principals.ts` keeps
// what these functions make and check.
import { createHmac, randomBytes, randomInt, timingSafeEqual } from "node:crypto";
import { encode } from "uqr";

import { WikiError } from "./errors.ts";

/** What every authenticator app reads without being told: SHA-1, six digits, thirty seconds. */
const DIGITS = 6;
const PERIOD = 30;
export const RECOVERY_CODES = 10;

const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/** Bytes as base32 (RFC 4648), without the `=` at the end, as an app expects a secret. */
export function base32(bytes: Uint8Array): string {
  let [text, bits, held] = ["", 0, 0];
  for (const byte of bytes) {
    held = ((held << 8) | byte) & 0xffff;
    bits += 8;
    while (bits >= 5) {
      bits -= 5;
      text += ALPHABET[(held >>> bits) & 31];
    }
  }
  return bits ? text + ALPHABET[(held << (5 - bits)) & 31] : text;
}

/** The bytes of a base32 text. Spaces, padding and small letters are those of someone typing. */
export function fromBase32(text: string): Buffer {
  const bytes: number[] = [];
  let [bits, held] = [0, 0];
  for (const char of text.replace(/[\s=]/g, "").toUpperCase()) {
    const value = ALPHABET.indexOf(char);
    if (value < 0) throw new WikiError(400, `\`${char}\` is not a character of base32.`);
    held = ((held << 5) | value) & 0xfff;
    bits += 5;
    if (bits >= 8) {
      bits -= 8;
      bytes.push((held >>> bits) & 255);
    }
  }
  return Buffer.from(bytes);
}

/** The code of a counter (HOTP, RFC 4226): the HMAC-SHA-1 of the counter, cut to some digits. */
export function hotp(secret: Uint8Array, counter: number, digits = DIGITS): string {
  const moving = Buffer.alloc(8);
  moving.writeBigUInt64BE(BigInt(counter));
  const mac = createHmac("sha1", secret).update(moving).digest();
  const at = (mac[mac.length - 1] as number) & 15;
  return String((mac.readUInt32BE(at) & 0x7fffffff) % 10 ** digits).padStart(digits, "0");
}

/** The step of a moment: how many periods of thirty seconds passed since 1970. */
export const stepOf = (time: number): number => Math.floor(time / 1000 / PERIOD);

/** The code that an app shows at a moment, given in milliseconds (TOTP, RFC 6238). */
export function totp(secret: Uint8Array, time: number, digits = DIGITS): string {
  return hotp(secret, stepOf(time), digits);
}

const same = (a: string, b: string): boolean => a.length === b.length && timingSafeEqual(Buffer.from(a), Buffer.from(b));

/**
 * The step whose code this is: the current one, or the one before or after it, since the clock
 * of a phone drifts. Null when it is the code of none of them. Every candidate is compared, so
 * the time does not tell which one matched.
 */
export function stepOfCode(secret: Uint8Array, code: string, time: number): number | null {
  const now = stepOf(time);
  let found: number | null = null;
  for (const step of [now + 1, now, now - 1]) if (same(hotp(secret, step), code)) found = step;
  return found;
}

/** A new secret: 160 bits, the length that RFC 4226 recommends. */
export const newSecret = (): Buffer => randomBytes(20);

/**
 * The address that an app reads from the QR code. It names the wiki and the person, so the app
 * lists the code under both, and says the parameters even though they are the defaults.
 */
export function otpauth(secret: Uint8Array, account: string, issuer: string): string {
  // A colon separates the wiki from the person, so neither has one.
  const [wiki, person] = [issuer.replace(/[:[\]]/g, "") || "lonely-wiki", account.replace(/:/g, "")];
  const values = new URLSearchParams({ secret: base32(secret), issuer: wiki, algorithm: "SHA1", digits: String(DIGITS), period: String(PERIOD) });
  return `otpauth://totp/${encodeURIComponent(wiki)}:${encodeURIComponent(person)}?${values}`;
}

/**
 * A text as a QR code: its rows from the top, each a text of `1` for a dark module and `0` for
 * a light one, without the quiet zone around it. The screens draw it; nothing leaves the wiki.
 */
export function qr(text: string): string[] {
  return encode(text, { ecc: "M", border: 0 }).data.map((row) => row.map((dark) => (dark ? "1" : "0")).join(""));
}

/** The letters of a recovery code: Crockford's base32, which has no `i`, `l`, `o` or `u`. */
const READABLE = "0123456789abcdefghjkmnpqrstvwxyz";

/** Ten codes of 60 bits each, written in three groups: `7k2m-9xw4-c0de`. */
export function newRecoveryCodes(): string[] {
  return Array.from({ length: RECOVERY_CODES }, () => {
    const letters = Array.from({ length: 12 }, () => READABLE[randomInt(32)]).join("");
    return `${letters.slice(0, 4)}-${letters.slice(4, 8)}-${letters.slice(8)}`;
  });
}

/**
 * What someone typed, as the wiki compares it: no spaces and no hyphens, in small letters. In a
 * recovery code the letters that it never has are read as the digits they look like.
 */
export function typed(code: string): { app: string } | { recovery: string } {
  const plain = code.replace(/[\s-]/g, "").toLowerCase();
  if (/^\d{6}$/.test(plain)) return { app: plain };
  return { recovery: plain.replace(/o/g, "0").replace(/[il]/g, "1") };
}
