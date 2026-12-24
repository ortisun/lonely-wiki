// What the files of tools/compare/requests share.
import { createHmac } from "node:crypto";

/** The bytes of a key written in base32, as an authenticator app reads it. */
export function fromBase32(text) {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  const bytes = [];
  let bits = 0;
  let held = 0;
  for (const letter of text) {
    held = ((held << 5) | alphabet.indexOf(letter)) & 0xfff;
    bits += 5;
    if (bits >= 8) {
      bits -= 8;
      bytes.push((held >>> bits) & 255);
    }
  }
  return Buffer.from(bytes);
}

/** The code that an authenticator app shows now, or some steps of 30 seconds from now. */
export function totp(secret, steps = 0) {
  const moving = Buffer.alloc(8);
  moving.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30000) + steps));
  const mac = createHmac("sha1", secret).update(moving).digest();
  const at = mac[mac.length - 1] & 15;
  return String((mac.readUInt32BE(at) & 0x7fffffff) % 1e6).padStart(6, "0");
}

/**
 * Waits for the next step of 30 seconds when the current one ends within `seconds`, so that
 * the requests that follow see one code of the app and not two.
 */
export async function steady(seconds = 10) {
  const left = 30_000 - (Date.now() % 30_000);
  if (left < seconds * 1000) await new Promise((done) => setTimeout(done, left + 50));
}
