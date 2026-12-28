import { describe, expect, it } from "vitest";

import { type Move, type Plan, blocked, coversReferences, destination, foldersOf, inFolder, normalized, writes } from "../src/move-plan.ts";

const move: Move = { path: "Banks/Acquirer.md", new_path: "Cards/Acquirer.md", base_revision: 2 };

describe("moving a document", () => {
  it("offers intermediate folders once and keeps the complete file name on drop", () => {
    expect(foldersOf([{ path: "A/B/one.md" }, { path: "A/B/two.png" }, { path: "Home.md" }])).toEqual(["A", "A/B"]);
    expect(inFolder("A/map.v2.drawio", "B/C")).toBe("B/C/map.v2.drawio");
    expect(inFolder("B/C/map.v2.drawio", "")).toBe("map.v2.drawio");
  });
  it("refuses invalid paths, aliases of the current path and format changes", () => {
    expect(destination(move)).toBeNull();
    expect(destination({ ...move, new_path: "../Other.md" })).toBe("invalid");
    expect(destination({ ...move, new_path: "/baNks/Acquírer.md" })).toBe("same");
    expect(destination({ ...move, new_path: "Other.mmd" })).toBe("format");
    expect(normalized({ ...move, new_path: " /Cards/Acquirer.md " })).toEqual(move);
  });
  const plan: Plan = {
    may_publish: false, move_revision: 11,
    edits: [{ action: "write", ...move }, { action: "write", path: "Home.md", before: "[[Banks/Acquirer]]", content: "[[Cards/Acquirer]]", base_revision: 11 }],
    reports: [{ path: move.path, does: "move", problems: [], warnings: [] }, { path: "Home.md", does: "edit", problems: [], warnings: [] }],
  };
  it("preserves revisions and sends only the reviewed writes", () => {
    expect(JSON.parse(JSON.stringify(writes(plan)))).toEqual([
      { action: "write", ...move }, { action: "write", path: "Home.md", content: "[[Cards/Acquirer]]", base_revision: 11 },
    ]);
    expect(plan.edits[1]?.before).toBe("[[Banks/Acquirer]]");
  });
  it("stops approval if a new backlink needs an edit or a reviewed revision changed", () => {
    const proposal = plan.edits.map((edit) => ({
      path: edit.path, new_path: edit.new_path ?? null, base_revision_id: edit.base_revision!, after: edit.content ?? null,
    }));
    expect(coversReferences(plan, proposal)).toBe(true);
    expect(coversReferences(plan, proposal.slice(0, 1))).toBe(false);
    expect(coversReferences(plan, proposal.map((edit) => ({ ...edit, base_revision_id: 23 })))).toBe(false);
    expect(coversReferences(plan, proposal.map((edit) => ({ ...edit, after: "other text" })))).toBe(false);
  });
  it("allows proposals and blocks incomplete, conflicting or silently merged plans", () => {
    expect(blocked(plan)).toBe(false);
    expect(blocked({ ...plan, edits: [], reports: [] })).toBe(true);
    expect(blocked({ ...plan, reports: plan.reports.slice(1) })).toBe(true);
    for (const change of [{ merged: true }, { problems: ["occupied"] }, { conflict: 3 }]) {
      expect(blocked({ ...plan, reports: [plan.reports[0]!, { ...plan.reports[1]!, ...change }] })).toBe(true);
    }
  });
});
