// The cases of `together` for `fixtures/server/together.json`: what `fixtures.test.ts` asks the
// `yjs`, the `lib0` and the `y-protocols` of this server, and the `seeded` and `rewrite` of
// `together.ts`, when it writes the file. `crates/server/tests/together.rs` gives `yrs` and the
// code of `crates/server/src/together/` the same bytes, and must get the same answers: the
// same bytes for a seed, for the difference of a `rewrite`, for a state vector and for what
// the cursors say, and the same text for updates in any order.
import * as decoding from "lib0/decoding";
import * as encoding from "lib0/encoding";
import { Awareness, applyAwarenessUpdate, encodeAwarenessUpdate, removeAwarenessStates } from "y-protocols/awareness";
import * as Y from "yjs";

import { rewrite, seeded } from "../src/together.ts";
import { Chance } from "./fixtures.cases.ts";

interface Case { name: string; call: string; args: unknown[]; expected?: unknown }

const base64 = (bytes: Uint8Array): string => Buffer.from(bytes).toString("base64");
const bytes = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "base64"));
/** A number as a text, since JSON has no `NaN`, no `Infinity` and no whole number past 2^53. */
const said = (number: number): string => String(number);

// ---------------------------------------------------------------------------------------------
// The calls

/** The text of a revision as a document: the bytes. */
const seed = (revision: number, content: string): string => base64(seeded(revision, content));

/** What a copy of a text gains when it is rewritten, as the session takes it from the copy. */
function rewritten(client: number, revision: number, from: string, to: string): unknown {
  const doc = new Y.Doc();
  doc.clientID = client;
  Y.applyUpdate(doc, seeded(revision, from));
  const before = Y.encodeStateVector(doc);
  rewrite(doc.getText("text"), from, to);
  return { update: base64(Y.encodeStateAsUpdate(doc, before)), text: doc.getText("text").toString(), vector: base64(Y.encodeStateVector(doc)) };
}

/** What people write: plain words, accents, scripts of three bytes, marks that join, and characters of two units. */
const POOLS: Readonly<Record<string, readonly string[]>> = {
  ascii: ["the ", "bank ", "sends ", "files ", "at night", ".\n", "# Title\n\n", "- item\n", "**bold** ", "`code` ", "[[Link]] ", "| a | b |\n", "\n\n", "x", " ", "\t"],
  latin: ["ação ", "coração ", "não ", "São Paulo ", "às ", "órgão ", "über ", "naïve ", "œuvre ", "€ ", "“aspas” ", "the ", ".\n"],
  wide: ["漢字", "仮名交じり文", "한국어 ", "ไทย", "नमस्ते ", "עברית ", "العربية ", "ελληνικά ", "e\u0301", "a\u0308\u0323", "\u200d", "\ufeff", "ação "],
  astral: ["😀", "😁", "🧑‍🤝‍🧑", "🇧🇷", "👍🏽", "𝒜", "𠮷", "🏳️‍🌈", "🚀", "𐍈", "\u{10FFFF}", "the ", "漢字", "\n"],
};
const POOL_NAMES = Object.keys(POOLS);
const words = (chance: Chance, pool: string, most: number): string => Array.from({ length: chance.between(0, most) }, () => chance.pick(POOLS[pool] as readonly string[])).join("");
/** A place that is not between the two units of one character, as an editor gives. */
const whole = (text: string, at: number): number => {
  const [unit, before] = [text.charCodeAt(at), text.charCodeAt(at - 1)];
  return at > 0 && at < text.length && unit >= 0xdc00 && unit <= 0xdfff && before >= 0xd800 && before <= 0xdbff ? at - 1 : at;
};

/**
 * Some people write one text, each in a document of its own, and now and then one gets what
 * another has. Answers every update in the order in which it was made, what the text is when
 * everyone has everything, and orders of the same updates that a connection never gives:
 * the last first, two by chance, and the ones that the case names.
 */
function written(from: number, clients: number, steps: number, pool: string, more: number[][] = []): unknown {
  const chance = new Chance(from);
  const start = seeded(chance.between(1, 5000), words(chance, pool, 12));
  const updates: Uint8Array[] = [start];
  let acting = -1;
  const docs = Array.from({ length: clients }, (_, at) => {
    const doc = new Y.Doc();
    // The number that a browser draws: 32 bits at random.
    doc.clientID = 100_000 + chance.below(4_294_000_000) + at;
    Y.applyUpdate(doc, start);
    doc.on("update", (update: Uint8Array) => { if (acting === at) updates.push(update); });
    return doc;
  });
  // Each edit is undone by itself, whatever the time between two of them.
  const undo = docs.map((doc) => new Y.UndoManager(doc.getText("text"), { captureTimeout: 0 }));
  for (let step = 0; step < steps; step += 1) {
    const at = chance.below(clients);
    const text = (docs[at] as Y.Doc).getText("text");
    const now = text.toString();
    const roll = chance.next();
    acting = at;
    if (roll < 0.5) text.insert(whole(now, chance.below(now.length + 1)), words(chance, pool, 3) || "x");
    else if (roll < 0.75 && now.length) {
      const place = whole(now, chance.below(now.length));
      const end = whole(now, Math.min(now.length, place + chance.between(1, 6)));
      if (end > place) text.delete(place, end - place);
    } else if (roll < 0.8) (undo[at] as Y.UndoManager).undo();
    acting = -1;
    // Someone gets what another has, as a browser that comes back does.
    if (chance.is(0.3)) {
      const [giver, taker] = [docs[chance.below(clients)] as Y.Doc, docs[chance.below(clients)] as Y.Doc];
      Y.applyUpdate(taker, Y.encodeStateAsUpdate(giver, Y.encodeStateVector(taker)));
    }
  }
  const all = new Y.Doc();
  for (const update of updates) Y.applyUpdate(all, update);
  const order = updates.map((_, at) => at);
  const shuffled = (): number[] => {
    const list = [...order];
    for (let at = list.length - 1; at > 0; at -= 1) {
      const other = chance.below(at + 1);
      [list[at], list[other]] = [list[other] as number, list[at] as number];
    }
    return list;
  };
  const orders = [[...order].reverse(), shuffled(), shuffled(), ...more];
  // `yjs` has the whole text after any order of the same updates.
  for (const one of orders) {
    const doc = new Y.Doc();
    for (const at of one) Y.applyUpdate(doc, updates[at] as Uint8Array);
    if (doc.getText("text").toString() !== all.getText("text").toString()) throw new Error("yjs has another text after another order");
  }
  return {
    updates: updates.map(base64), orders,
    text: all.getText("text").toString(), vector: base64(Y.encodeStateVector(all)), state: base64(Y.encodeStateAsUpdate(all)),
  };
}

/** A number of the wire as `lib0` reads it, and as it writes it back. */
function varuint(given: string): unknown {
  try {
    const number = decoding.readVarUint(decoding.createDecoder(bytes(given)));
    // `lib0` never finishes writing `Infinity`.
    if (number === Number.POSITIVE_INFINITY) return { number: said(number) };
    const encoder = encoding.createEncoder();
    encoding.writeVarUint(encoder, number);
    return { number: said(number), written: base64(encoding.toUint8Array(encoder)) };
  } catch (error) {
    return { refused: (error as Error).message };
  }
}

/** A state vector as `yjs` reads it: each client and its clock, in the order of the bytes. */
function vectorOf(given: string): unknown {
  try {
    return [...Y.decodeStateVector(bytes(given))].map(([client, clock]) => [said(client), said(clock)]);
  } catch {
    return { refused: true };
  }
}

/** What a document gives someone who has a state vector: the bytes, and the text of who had nothing. */
function lacking(from: number, given: string): unknown {
  const { updates } = written(from, 2, 12, "latin") as { updates: string[] };
  const doc = new Y.Doc();
  for (const update of updates) Y.applyUpdate(doc, bytes(update));
  try {
    return { updates, update: base64(Y.encodeStateAsUpdate(doc, bytes(given))) };
  } catch {
    return { updates, refused: true };
  }
}

/** A text of JSON as JavaScript reads it and writes it again. */
function json(text: string): unknown {
  try {
    return { written: JSON.stringify(JSON.parse(text)) };
  } catch {
    return { refused: true };
  }
}

type Step = { apply: string } | { remove: number[] };
/** A number of the wire, or the bytes of one that `lib0` does not write. */
type Wire = number | number[];

/** An update of the cursors, with each state as the text that a browser sent. */
function cursors(entries: [Wire, Wire, string][]): string {
  const encoder = encoding.createEncoder();
  const put = (number: Wire) => (typeof number === "number" ? encoding.writeVarUint(encoder, number) : encoding.writeUint8Array(encoder, new Uint8Array(number)));
  encoding.writeVarUint(encoder, entries.length);
  for (const [client, clock, state] of entries) {
    put(client);
    put(clock);
    encoding.writeVarString(encoder, state);
  }
  return base64(encoding.toUint8Array(encoder));
}

/**
 * The cursors of a session as the server keeps them: what everyone is sent after each step,
 * and what a new browser is sent at the end.
 */
function aware(own: number, steps: Step[]): unknown {
  const doc = new Y.Doc();
  doc.clientID = own;
  const awareness = new Awareness(doc);
  awareness.setLocalState(null);
  let sent: string[] = [];
  const listen = ({ added, updated, removed }: { added: number[]; updated: number[]; removed: number[] }) => {
    sent.push(base64(encodeAwarenessUpdate(awareness, [...added, ...updated, ...removed])));
  };
  awareness.on("update", listen);
  const told = steps.map((step) => {
    sent = [];
    if ("apply" in step) applyAwarenessUpdate(awareness, bytes(step.apply), null);
    else removeAwarenessStates(awareness, step.remove, null);
    return sent;
  });
  const here = [...awareness.getStates().keys()];
  const end = here.length ? base64(encodeAwarenessUpdate(awareness, here)) : null;
  // Ending the cursors says once more that the server shows none, which no step said.
  awareness.off("update", listen);
  awareness.destroy();
  doc.destroy();
  return { told, here: here.map(said), end };
}

export const TOGETHER_CALLS: Readonly<Record<string, (...args: any[]) => unknown>> = { seeded: seed, rewritten, written, varuint, vectorOf, lacking, json, aware };

// ---------------------------------------------------------------------------------------------
// The inputs of the calls

/** The start of a text, cut between two characters and never inside one, so that the name is a text that every reader of JSON takes. */
const short = (text: string): string => { const all = [...text]; return JSON.stringify(all.length > 40 ? `${all.slice(0, 40).join("")}…` : text); };
const PAGE = "# Clearing\n\nThe bank sends the files at night.\n\nThe shop is paid the next day.\n";

function seeds(count: number): Case[] {
  const chance = new Chance(41);
  const fixed: [number, string][] = [
    [1, ""], [1, "a"], [41, "Olá"], [7, PAGE], [3, "a😀b"], [2_147_483_647, "the last revision of the database"],
    // A number of a client above 32 bits, which `lib0` writes in more bytes.
    [4_294_967_296, "above 32 bits"], [4_294_967_301, "ação 😀"], [2 ** 40 + 7, "漢字"], [Number.MAX_SAFE_INTEGER, "the largest whole number of JavaScript"],
    [9, "\ufeffa mark at the start"], [9, "e\u0301 a\u0308\u0323 \u200d"], [12, "🧑‍🤝‍🧑🇧🇷👍🏽"], [5, "\u{10FFFF}"], [6, "\r\n\ttabs and ends\r\n"],
  ];
  const drawn = Array.from({ length: count }, (): [number, string] => [chance.between(1, 90_000), words(chance, chance.pick(POOL_NAMES), 30)]);
  return [...fixed, ...drawn].map(([revision, content]) => ({ name: `the seed of revision ${revision}, ${short(content)}`, call: "seeded", args: [revision, content] }));
}

function rewrites(count: number): Case[] {
  const chance = new Chance(86);
  const fixed: [string, string][] = [
    ["", ""], ["", "new"], ["old", ""], ["same", "same"], [PAGE, PAGE.replace("at night", "in the morning")], [PAGE, `${PAGE}\nA line at the end.\n`], [PAGE, `A line at the start.\n\n${PAGE}`],
    // A character of two units is changed whole, whichever of its halves differs.
    ["a😀b", "a😁b"], ["a😀b", "a😀😀b"], ["😀", "😁"], ["😀😁", "😁😀"], ["a😀", "a"], ["😀b", "b"], ["x😀y😀z", "x😀z"], ["𝒜𝒜𝒜", "𝒜𝒜"], ["a𝒜", "a𝔅"], ["𝒜a", "𝔅a"],
    ["🧑‍🤝‍🧑", "🧑‍🤝‍🧑🧑‍🤝‍🧑"], ["🇧🇷", "🇵🇹"], ["ação", "acao"], ["e\u0301", "é"], ["abcabc", "abc"], ["abc", "abcabc"], ["aaaa", "aa"], ["aa", "aaaa"],
  ];
  const drawn = Array.from({ length: count }, (): [string, string] => {
    const pool = chance.pick(POOL_NAMES);
    const from = words(chance, pool, 25);
    // The other text is the same with a piece taken out, put in or changed, or another text.
    if (chance.is(0.15)) return [from, words(chance, pool, 25)];
    const start = whole(from, chance.below(from.length + 1));
    const end = whole(from, Math.min(from.length, start + chance.below(12)));
    return [from, from.slice(0, start) + (chance.is(0.7) ? words(chance, pool, 4) : "") + from.slice(chance.is(0.7) ? end : start)];
  });
  return [...fixed, ...drawn].map(([from, to], at) => ({ name: `${short(from)} rewritten as ${short(to)}`, call: "rewritten", args: [3_000_000_000 + at, 1 + (at % 97), from, to] }));
}

function scripts(count: number): Case[] {
  const chance = new Chance(57);
  const drawn = Array.from({ length: count }, (_, at) => {
    const [clients, steps, pool] = [chance.between(2, 4), chance.between(8, 40), POOL_NAMES[at % POOL_NAMES.length] as string];
    return { name: `${clients} people write ${steps} times (${pool})`, call: "written", args: [1000 + at, clients, steps, pool] };
  });
  // Three orders, of 8,200 tried, after which `yrs` 0.28.2 still held updates waiting for
  // words that it had by then, where `yjs` had the whole text.
  const waiting: [number, number, number, string, number[][]][] = [
    [1102, 4, 19, "wide", [[11, 2, 3, 10, 5, 7, 1, 16, 9, 0, 13, 6, 15, 14, 12, 4, 8], [3, 5, 10, 16, 8, 15, 6, 1, 2, 7, 0, 12, 11, 13, 14, 4, 9]]],
    [1135, 2, 27, "astral", [[4, 5, 15, 7, 11, 1, 18, 13, 16, 0, 17, 10, 8, 14, 2, 12, 3, 9, 6]]],
  ];
  return [...drawn, ...waiting.map((args) => ({ name: `${args[1]} people write ${args[2]} times (${args[3]}), and the updates come in an order that leaves yrs waiting`, call: "written", args }))];
}

/** A number of the wire: `zeros` bytes that only say that more come, and a last one. */
const padded = (zeros: number, last: number): number[] => [...Array<number>(zeros).fill(0x80), last];

function numbers(): Case[] {
  const fixed: number[][] = [
    [0], [1], [127], [0x80, 0x01], [0xac, 0x02], [0xff, 0x7f], [0x80, 0x00], [0x80, 0x80, 0x00], [0xff, 0xff, 0xff, 0xff, 0x0f], [0x80, 0x80, 0x80, 0x80, 0x10],
    // The largest whole number of JavaScript, and what comes after it.
    [255, 255, 255, 255, 255, 255, 255, 0x0f], [255, 255, 255, 255, 255, 255, 255, 0x10], [255, 255, 255, 255, 255, 255, 255, 0x7f],
    [128, 128, 128, 128, 128, 128, 128, 128, 0x7f], [255, 255, 255, 255, 255, 255, 255, 255, 0x7f], [255, 255, 255, 255, 255, 255, 255, 255, 0x00],
    padded(8, 1), padded(9, 1), padded(20, 3), padded(100, 1), padded(146, 1), padded(146, 0x7f), padded(147, 1), padded(147, 0), padded(148, 1), padded(200, 0), padded(300, 5),
    [], [0x80], [0xff, 0xff], padded(40, 0x80),
  ];
  const chance = new Chance(12);
  const drawn = Array.from({ length: 60 }, () => {
    const length = chance.between(1, 12);
    return Array.from({ length }, (_, at) => (at === length - 1 ? chance.below(128) : 128 + chance.below(128)));
  });
  return [...fixed, ...drawn].map((given) => ({ name: `the number in ${given.length} bytes${given.length <= 12 ? ` (${given.join(" ")})` : ""}`, call: "varuint", args: [base64(new Uint8Array(given))] }));
}

function vectors(): Case[] {
  const fixed: number[][] = [
    [0], [1, 41, 3], [2, 5, 1, 9, 7], [2, 5, 1, 5, 7], [3, 5, 1, 5, 7, 5, 2], [0, 9, 9], [1, 41], [5, 1], [], [0x80],
    [1, 255, 255, 255, 255, 255, 255, 255, 0x7f, 1], [1, ...padded(147, 1), 4], [1, 41, ...padded(147, 0)], [2, ...padded(147, 0), 1, ...padded(147, 0), 2], [...padded(147, 0), 41, 3], [1, 0x80, 0x80, 0x00, 5],
  ];
  return fixed.map((given) => ({ name: `the state vector in ${given.length} bytes${given.length <= 12 ? ` (${given.join(" ")})` : ""}`, call: "vectorOf", args: [base64(new Uint8Array(given))] }));
}

function lacks(): Case[] {
  const chance = new Chance(77);
  return Array.from({ length: 24 }, (_, at) => {
    const from = 5000 + at;
    const { updates, vector } = written(from, 2, 12, "latin") as { updates: string[]; vector: string };
    // The vector of someone who has nothing, who has everything, or who has some of the updates.
    const some = new Y.Doc();
    for (const update of updates.slice(0, 1 + chance.below(updates.length))) Y.applyUpdate(some, bytes(update));
    const whole = [...Y.decodeStateVector(bytes(vector))];
    const hand = (entries: [number, number][]): string => {
      const encoder = encoding.createEncoder();
      encoding.writeVarUint(encoder, entries.length);
      for (const [client, clock] of entries) { encoding.writeVarUint(encoder, client); encoding.writeVarUint(encoder, clock); }
      return base64(encoding.toUint8Array(encoder));
    };
    const given = [
      base64(new Uint8Array([0])), vector, base64(Y.encodeStateVector(some)),
      // A clock past what the document has, a client that it does not have, and a client that comes twice.
      hand(whole.map(([client, clock]) => [client, clock + 1000])), hand([[7, 3], ...whole.slice(0, 1)]), hand([...whole, ...whole.map(([client]): [number, number] => [client, 0])]),
      // A clock inside a piece of text.
      hand(whole.map(([client, clock]) => [client, Math.max(0, clock - 1 - chance.below(3))])), base64(new Uint8Array([5, 1])),
    ][at % 8] as string;
    return { name: `what a document gives for the state vector ${at % 8} of 8`, call: "lacking", args: [from, given] };
  });
}

function texts(): Case[] {
  const chance = new Chance(64);
  const fixed = [
    `{ "user" : { "name" : "Eva" }, "s" : "\\u00e9\\/" }`, `{"user":{"name":"Eva"},"n":1e999}`, `{"user":{"name":"Eva"},"n":-1e999}`, `{"user":{"name":"Eva"},"s":"\\ud83d"}`,
    `{"s":"\\ud83d\\ude00 \\uDE00"}`, `{"s":"\\ude00\\ud83d"}`, `{"user":{"name":"Eva"},"user":{"name":"Ana"}}`, `{"b":1,"a":2,"b":3}`,
    `{"b":1,"10":2,"2":3,"01":4,"4294967295":5,"4294967294":6,"-1":7,"1.5":8,"0":9}`, `[1.0, -0, 1e21, 1E-7, 0.000001, 12345678901234567890, 5e-324, -1e-999, 1e400, 0.1e1, 100e-2]`,
    `[9007199254740993, 123456789012345680000, 1.7976931348623157e308, 1.7976931348623159e308, 4.9e-324, 2e-324]`, "\t[ true , false,null ]\r\n",
    `"a\\"\\\\\\b\\f\\n\\r\\t\\u0001\\u001f\\u007f\\u2028\\u2029"`, "0", "-0", `""`, "{}", "[]", "null", `{"__proto__":{"user":1},"constructor":2,"toString":3}`, `{"":1,"":2}`,
    `"😀"`, `"\u2028"`, `{"cursor":{"anchor":{"type":null,"tname":"text","item":{"client":123,"clock":5},"assoc":0}},"user":{"name":"Eva","color":2}}`,
    "", " ", "{not json", "{'a':1}", "[1,]", `{"a":1,}`, "01", "1.", ".5", "+1", "1e", "- 1", "NaN", "Infinity", "undefined", "nul", `"a`, `"\\x41"`, `"\\u12"`, `"a\nb"`, `"\u0001"`,
    "[1] 2", `{"a" 1}`, "{a:1}", "\ufeff{}", "\u00a01", "[", "{", "tru", `"\\ud83d`, "1 //x", "1e+", "0x10", "1_000", "--1", "[,1]", `{"a":}`, `"\t"`, "true false", "\u000b1", "\f1",
    `${"[".repeat(128)}${"]".repeat(128)}`, `${"{\"a\":".repeat(100)}1${"}".repeat(100)}`,
  ];
  // Texts made of the marks of JSON, most of which are not JSON.
  const marks = ["{", "}", "[", "]", ":", ",", `"a"`, `"b"`, "1", "-2.5e3", "true", "null", " ", `"\\u00e9"`, `"\\ud83d"`, "0", `"1"`, `"0"`];
  const drawn = Array.from({ length: 150 }, () => Array.from({ length: chance.between(1, 9) }, () => chance.pick(marks)).join(""));
  // And values that are JSON, written with spaces, escapes, keys that come twice and keys that are numbers.
  const value = (depth: number): string => {
    const roll = chance.below(depth > 2 ? 6 : 9);
    if (roll === 0) return String(chance.pick([0, -0, 1, -1, 0.5, 1e21, 1e-7, 123456789, 2 ** 53, 1.5e300, 5e-324]));
    if (roll === 1) return chance.pick(["1e999", "1.0", "1E2", "-0.0", "10e-1", "0e0", "1e-400"]);
    if (roll === 2) return chance.pick(["true", "false", "null"]);
    if (roll <= 5) return chance.pick([`"Eva"`, `""`, `"a\\u0062c"`, `"\\ud83d\\ude00"`, `"\\udc00"`, `"é"`, `"\\/"`, `"\\u0000"`, `"😀"`, `"\\u007f"`]);
    const gap = () => chance.pick(["", " ", "\n", "\t "]);
    if (roll <= 7) return `{${gap()}${Array.from({ length: chance.below(4) }, () => `${chance.pick([`"user"`, `"name"`, `"a"`, `"2"`, `"10"`, `"01"`, `"a"`, `""`])}${gap()}:${gap()}${value(depth + 1)}`).join(`${gap()},${gap()}`)}${gap()}}`;
    return `[${gap()}${Array.from({ length: chance.below(4) }, () => value(depth + 1)).join(`,${gap()}`)}${gap()}]`;
  };
  const made = Array.from({ length: 150 }, () => value(0));
  return [...fixed, ...drawn, ...made].map((text) => ({ name: `the JSON ${short(text)}`, call: "json", args: [text] }));
}

function awarenesses(): Case[] {
  const eva = `{"user":{"name":"Eva"}}`;
  const apply = (...entries: [Wire, Wire, string][]): Step => ({ apply: cursors(entries) });
  // A number that `lib0` reads as `NaN`: 148 bytes.
  const nan = padded(147, 0);
  const fixed: [string, number, Step[]][] = [
    ["a cursor that comes, moves and goes", 900, [apply([111, 1, eva]), apply([111, 2, `{"user":{"name":"Eva"},"cursor":{"anchor":5}}`]), apply([111, 2, "null"]), apply([111, 2, "null"])]],
    ["a cursor that comes back with the clock it had, and then with the next", 900, [apply([111, 4, eva]), { remove: [111] }, apply([111, 4, eva]), apply([111, 5, eva])]],
    ["a clock that is not newer", 900, [apply([111, 0, eva]), apply([111, 3, eva]), apply([111, 3, `{"n":2}`]), apply([111, 2, `{"n":3}`]), apply([222, 3, "null"]), apply([222, 3, eva]), apply([222, 4, eva])]],
    ["the added, then the changed, then the removed", 900, [apply([111, 1, eva], [222, 1, eva]), apply([222, 2, "null"], [111, 2, eva], [333, 1, eva]), { remove: [333, 999, 111] }]],
    ["a state that is written again as JavaScript writes it", 900, [apply([111, 1, `{ "user" : { "name" : "Eva" }, "s" : "\\u00e9\\/" }`]), apply([112, 1, `{"user":{"name":"Eva"},"n":1e999}`]), apply([113, 1, `{"user":{"name":"Eva"},"s":"\\ud83d"}`]), apply([114, 1, `{"b":1,"10":2,"2":3,"b":4}`])]],
    ["a state that JavaScript takes for false", 900, [apply([111, 1, "0"], [112, 1, `""`], [113, 1, "false"], [114, 1, "[]"], [115, 1, "1e-999"], [116, 1, `"0"`]), { remove: [112, 999, 111] }, apply([113, 1, "null"])]],
    ["a state under the number of the server", 900, [apply([900, 1, eva]), apply([900, 2, eva]), apply([900, 9, "null"]), apply([900, 9, "null"]), { remove: [900] }, apply([900, 11, eva]), apply([900, 12, eva])]],
    ["a state that is false under the number of the server", 900, [apply([900, 2, "0"]), apply([900, 5, "null"]), apply([900, 6, eva])]],
    ["a client and a clock past what a whole number of JavaScript holds", 900, [apply([2 ** 60, 2 ** 70, eva]), apply([2 ** 60, 2 ** 70, "null"]), apply([padded(100, 1), padded(120, 1), eva])]],
    ["a client and a clock that are not numbers", 900, [apply([nan, 3, eva]), apply([nan, 4, `{"n":1}`]), apply([0, 4, eva]), apply([5, nan, eva]), apply([nan, 4, "null"])]],
    ["a count that is not a number", 900, [{ apply: base64(new Uint8Array([...nan, 111, 1, 2, 123, 125])) }, apply([111, 1, eva])]],
  ];
  const chance = new Chance(19);
  const states = [eva, `{"user":{"name":"Ana","color":3},"cursor":null}`, "null", "null", "{}", "0", `"x"`, `{ "a" : [1, 2.0, 1e999] }`, `{"s":"\\ud83d"}`, "[]", "true"];
  const drawn = Array.from({ length: 40 }, (_, at): [string, number, Step[]] => [
    `cursors that come and go (${at})`, 900,
    Array.from({ length: chance.between(4, 14) }, (): Step =>
      chance.is(0.2)
        ? { remove: Array.from({ length: chance.between(1, 3) }, () => chance.pick([111, 222, 333, 900])) }
        : apply(...Array.from({ length: chance.between(1, 3) }, (): [Wire, Wire, string] => [chance.pick([111, 222, 333, 900]), chance.below(6), chance.pick(states)]))),
  ]);
  return [...fixed, ...drawn].map(([name, own, steps]) => ({ name, call: "aware", args: [own, steps] }));
}

export function togetherInputs(): Record<string, { about: string; cases: Case[] }> {
  return {
    "together.json": {
      about: "The bytes of writing together: apps/server/src/together.ts with yjs, lib0 and y-protocols, and crates/server/src/together/ with yrs. Written by apps/server/test/fixtures.test.ts. Bytes are in base64. A number that JSON does not hold (NaN, Infinity, a whole number past 2^53) is a text.",
      cases: [...seeds(60), ...rewrites(140), ...scripts(48), ...numbers(), ...vectors(), ...lacks(), ...texts(), ...awarenesses()],
    },
  };
}
