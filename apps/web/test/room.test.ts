import { expect, it } from "vitest";
import * as Y from "yjs";
import { decode, encode, targetsIn, locate } from "../src/room.ts";

it("keeps a scene link through reordering, but never guesses a duplicate or deleted target", () => {
  const source = "  scenes:\n    - id: one\n    - id: two\n";
  expect(targetsIn(source, true).map(s => s.id)).toEqual(["one","two"]);
  expect(locate("scene:two",source,true)?.from).toBe(source.lastIndexOf("    -"));
  expect(locate("scene:two",source.replace("one","two"),true)).toBeNull();
  expect(locate("scene:two",source.replace("two","three"),true)).toBeNull();
  expect(locate("quote:Olá","Olá Olá",false)).toBeNull();
  expect(locate("quote:Olá","Hi Olá",false)?.from).toBe(3);
  const page = "Intro\n```lonely-chart\n<scene id=\"test\"/>\n```";
  expect(locate("scene:test",page,false)?.from).toBe(page.indexOf("<scene"));
});
it("transfers a large update without losing Unicode text", () => {
  const doc = new Y.Doc();
  doc.getText("text").insert(0,"Olá 🚀".repeat(24000));
  const other = new Y.Doc();
  Y.applyUpdate(other,decode(encode(Y.encodeStateAsUpdate(doc))));
  expect(other.getText("text").toString()).toBe(doc.getText("text").toString());
});

import { colorOf, stagePosition } from "../src/live-position.ts";

it("projects a shared point onto a different camera and hides it outside the scene", () => {
  const box = { left: 0, top: 20, right: 800, bottom: 520, a: 0.5, d: 0.5, e: 90, f: 70, scene: "sales" };
  expect(stagePosition(box, {x:220, y:130, scene:"sales"})).toEqual({x:200,y:135});
  expect(stagePosition(box, {x:220, y:130, scene:"bugs"})).toBeNull();
  expect(stagePosition(box, {x:1500, y:130, scene:"sales"})).toBeNull();
  expect(stagePosition(box, {x:NaN, y:130, scene:"sales"})).toBeNull();
});
it("uses a stable identity across the pointer, avatar and caret", () => {
  expect(colorOf("Ana")).toMatch(/^#[a-f0-9]{6}$/);
  expect(colorOf("Ana")).not.toEqual(colorOf("Bruno"));
});
