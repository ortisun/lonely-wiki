// How the screens draw the QR code that the server answers as rows of `1` and `0`.
import { describe, expect, it } from "vitest";

import { groups, qrPath } from "../src/qr.ts";

describe("the QR code of the second factor", () => {
  it("is one path of the dark runs of each row, inside a quiet zone of four modules", () => {
    expect(qrPath(["101", "011", "000"])).toEqual({ size: 11, path: "M4 4h1v1h-1zM6 4h1v1h-1zM5 5h2v1h-2z" });
  });

  it("covers each dark module once, and no light one", () => {
    const rows = ["1110111", "1000001", "0010100", "1111111"];
    const { path } = qrPath(rows);
    const dark = new Set<string>();
    for (const [, x, y, width] of path.matchAll(/M(\d+) (\d+)h(\d+)v1h-\d+z/g)) {
      for (let at = 0; at < Number(width); at++) {
        const key = `${Number(x) + at - 4},${Number(y) - 4}`;
        expect(dark.has(key)).toBe(false);
        dark.add(key);
      }
    }
    const expected = rows.flatMap((row, y) => [...row].flatMap((module, x) => (module === "1" ? [`${x},${y}`] : [])));
    expect([...dark].sort()).toEqual(expected.sort());
  });

  it("cuts the key in groups of four, for someone who types it", () => {
    expect(groups("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")).toEqual(["GEZD", "GNBV", "GY3T", "QOJQ", "GEZD", "GNBV", "GY3T", "QOJQ"]);
    expect(groups("ABCDE")).toEqual(["ABCD", "E"]);
    expect(groups("")).toEqual([]);
  });
});
