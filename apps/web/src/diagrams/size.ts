import { locale, t } from "../words.ts";

/** A size as people read it: 512 bytes, 14.2 kB, 3.1 MB. */
export function fileSize(bytes: number): string {
  const number = (value: number) => new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(value);
  if (bytes < 1000) return t("{count} bytes", { count: number(bytes) });
  return bytes < 1_000_000 ? `${number(bytes / 1000)} kB` : `${number(bytes / 1_000_000)} MB`;
}
