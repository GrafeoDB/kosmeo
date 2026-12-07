import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { buildPresetTs, PRESET_NAMES, type Tokens } from "../../scripts/sync-presets.ts";
import { PRESETS } from "../../src/presets/index.ts";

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

  it("gives print's categories four shapes in turn, and the others none", () => {
    expect(PRESETS.print.shapes).toEqual(["circle", "square", "triangle", "diamond", "circle", "square", "triangle", "diamond"]);
    for (const name of ["kosmeo", "neutral", "high-contrast", "colour-blind"] as const) {
      expect(PRESETS[name].shapes).toBeUndefined();
    }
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
