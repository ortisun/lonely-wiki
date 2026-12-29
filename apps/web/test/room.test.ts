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
