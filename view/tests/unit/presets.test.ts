import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { buildPresetTs, buildTokensCss, PRESET_NAMES, type Tokens } from "../../scripts/sync-presets.ts";
import { contrast } from "../../src/theme/contrast.ts";
import { PRESETS } from "../../src/presets/index.ts";
import { slotShape } from "../../src/graph/shapes.ts";

const view = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (file: string) => readFileSync(path.join(view, file), "utf8");

describe("colour presets", () => {
  it.each(PRESET_NAMES)("%s is what its tokens generate", async (name) => {
    const tokens = JSON.parse(read(`tokens/${name}.json`)) as Tokens;
    expect(read(`src/presets/${name}.ts`)).toBe(await buildPresetTs(name, tokens));
  });

  it("holds the five, kosmeo first, each with eight category colours on both sides", () => {
    expect(Object.keys(PRESETS)).toEqual(["kosmeo", "neutral", "high-contrast", "colour-blind", "print"]);
    for (const preset of Object.values(PRESETS)) {
      for (const side of [preset.light, preset.dark]) {
        expect(side.data).toHaveLength(8);
        expect(side.tokens["data-1"]).toBe(side.data[0]);
        expect(side.tokens.background).toBe(side.background);
      }
    }
  });

  it("gives the kit's default tokens.css kosmeo's tokens", async () => {
    expect(read("src/styles/tokens.css")).toBe(await buildTokensCss(JSON.parse(read("tokens/kosmeo.json")) as Tokens));
  });

  it.each(["dark", "light"] as const)("keeps high-contrast's %s side at 7:1 for text and 3:1 for marks (WCAG 1.4.11)", (mode) => {
    const side = PRESETS["high-contrast"][mode];
    const { tokens } = side;
    // Text: the DOM's on its grounds, and the canvas's captions
    for (const [text, ground] of [
      [tokens.foreground, tokens.background],
      [tokens.foreground, tokens.surface],
      [tokens["card-foreground"], tokens.card],
      [tokens["muted-foreground"], tokens.background],
      [side.label, side.background],
    ])
      expect(contrast(text, ground)).toBeGreaterThanOrEqual(7);
    // Marks: edges, nodes and the legend's swatches, on the canvas and on the floats' surface
    for (const mark of [side.edge, side.other, side.strongEdge!, side.highlight, ...side.data]) {
      expect(contrast(mark, side.background)).toBeGreaterThanOrEqual(3);
      expect(contrast(mark, side.surface)).toBeGreaterThanOrEqual(3);
    }
  });

  it("gives print's categories four shapes in turn, and the others none", () => {
    expect(PRESETS.print.shapes).toEqual(["circle", "square", "triangle", "diamond", "circle", "square", "triangle", "diamond"]);
    for (const name of ["kosmeo", "neutral", "high-contrast", "colour-blind"] as const) {
      expect(PRESETS[name].shapes).toBeUndefined();
    }
  });

  it.each(["dark", "light"] as const)("maps print's 8 slots to four shapes in two shades each, no two alike in greyscale (%s)", (mode) => {
    const { shapes } = PRESETS.print;
    const { data } = PRESETS.print[mode];
    const drawn = data.map((colour, slot) => ({ shape: slotShape(shapes, slot), colour }));
    expect(new Set(drawn.map((d) => d.shape)).size).toBe(4);
    for (let slot = 0; slot < 4; slot++) {
      // The slot 4 on shares its shape with the slot 4 before, in a shade at least 2:1 apart from it (the stated tolerance)
      expect(drawn[slot + 4].shape).toBe(drawn[slot].shape);
      expect(contrast(drawn[slot].colour, drawn[slot + 4].colour)).toBeGreaterThanOrEqual(2);
    }
    // Other, and a preset without shapes, draw circles: no shape of their own
    expect(slotShape(shapes, null)).toBeUndefined();
    expect(slotShape(PRESETS.kosmeo.shapes, 0)).toBeUndefined();
  });

  it("refuses a palette colour not written as #rrggbb", async () => {
    const tokens = JSON.parse(read("tokens/kosmeo.json")) as Tokens;
    tokens.light.input = "#fff";
    await expect(buildPresetTs("kosmeo", tokens)).rejects.toThrow(/"input" in light is #fff/);
  });

  it("refuses tokens that one side lacks", async () => {
    const tokens = JSON.parse(read("tokens/kosmeo.json")) as Tokens;
    delete tokens.dark["data-8"];
    await expect(buildPresetTs("kosmeo", tokens)).rejects.toThrow(/data-8/);
  });
});
