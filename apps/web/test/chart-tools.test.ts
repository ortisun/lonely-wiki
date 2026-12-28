import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { diagramBlock, diagramBlocks } from "@wiki-pp/core/blocks";
import { targets, effectChange, assetChanges, example, type Change } from "../src/diagrams/chart-edit.ts";
import catalog from "../src/diagrams/chart-catalog.json";
import { MOTION_FAMILIES, MOTIONS } from "../src/diagrams/chart-motion.ts";
import { blank } from "../src/templates.ts";

const edited = (source: string, changes: Change[]) => [...changes].reverse().reduce(
  (s, c) => s.slice(0, c.from) + c.insert + s.slice(c.to), source,
);

describe("chart++ story editing", () => {
  it("indexes every effect, symbol and vendor drawing from the pinned revision", () => {
    expect(Object.values(MOTION_FAMILIES).flat()).toEqual(Object.keys(MOTIONS));
    expect(Object.keys(MOTIONS)).toHaveLength(60);
    expect(catalog.easing).toHaveLength(13);
    expect(Object.values(catalog.sets).reduce((n, set) => n + Object.keys(set.items).length, 0)).toBe(13044);
    expect(Object.keys(catalog.stencils)).toHaveLength(68);
    expect(catalog.sets.brands.items.salesforce).toBeDefined();
    expect(catalog.sets.devicon.items.jira).toBeDefined();
  });

  it.skipIf(!process.env.LONELY_CHART_BIN)("validates the example with every effect in the configured player", () => {
    const dir = mkdtempSync(join(tmpdir(), "wiki-motion-"));
    try {
      const line = targets(example).find((item) => item.kind === "action")!;
      for (const [i, motion] of Object.keys(MOTIONS).entries()) {
        const action = effectChange(line, motion, catalog.easing[i % catalog.easing.length]!);
        writeFileSync(join(dir, motion + ".lcl"), edited(example, [action]));
      }
      execFileSync(process.env.LONELY_CHART_BIN!, ["validate", dir], { timeout: 60000 });
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }, 65000);

  it("preserves targets, timing and comments when changing and clearing a preset", () => {
    const line = "  - reveal: [first, second] # together";
    const effect = effectChange(targets(line)[0]!, "spring", "sine-in");
    expect(effect.insert).toBe("  - reveal: {target: [first, second], motion: spring, easing: sine-in} # together");
    const original = "  - hide: {motion: pop, target: first, duration: 600ms, easing: quint-in}";
    expect(effectChange(targets(original)[0]!, "", "").insert).toBe("  - hide: {target: first, duration: 600ms}");
    expect(targets("  # - reveal: hidden\n  - move: thing")).toEqual([]);
  });

  it("writes a drawing and just one import in a new story", () => {
    const source = blank("new.lcl");
    const draw = (text: string) => edited(text, assetChanges(text, targets(text)[0]!, "devicon", "jira", "0.1.0")!);
    const result = draw(source);
    expect(result).toContain("asset: devicon.jira");
    expect(result).toContain("assets: lonely-chart/devicon");
    expect(draw(result)).toBe(result);
    expect(diagramBlocks(diagramBlock("lonely-chart", example))).toHaveLength(1);
  });

  it("uses XML import aliases and leaves unsupported import structures alone", () => {
    const xml = '<lcl>\n<imports><import assets="lonely-chart/brands" as="b"/></imports>\n<appearance id="a" shape="rectangle"/>\n<hide target="a" motion="pop"/>\n</lcl>';
    const [shape, action] = targets(xml);
    expect(edited(xml, assetChanges(xml, shape!, "brands", "salesforce", "0.1.0")!)).toContain('asset="b.salesforce"');
    expect(effectChange(action!, "roll", "linear").insert).toBe('<hide target="a" motion="roll" easing="linear"/>');
    const custom = 'imports: []\nviews:\n  - {id: a, shape: rectangle}';
    expect(assetChanges(custom, targets(custom)[0]!, "brands", "jira", "0.1.0")).toBeNull();
  });
});
