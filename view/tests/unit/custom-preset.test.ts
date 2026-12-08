import { describe, expect, it } from "vitest";
import { PRESETS } from "../../src/presets/index.ts";
import { cssVariables, resolvePreset } from "../../src/presets/resolve.ts";

const { kosmeo } = PRESETS;
const mine = ["#aa0000", "#00aa00", "#0000aa", "#aaaa00", "#aa00aa", "#00aaaa", "#555555", "#999999"];

describe("custom presets", () => {
  it("gives an other left out the side's edge, which owns the input token they share", () => {
    const side = resolvePreset({ light: { edge: "#123456", tokens: { input: "#654321" } } }).light;
    expect(side.other).toBe("#123456");
    expect(side.tokens.input).toBe("#123456");
    expect(resolvePreset({ light: { edge: "#123456", other: "#abcdef" } }).light.other).toBe("#abcdef");
  });

  it("takes everything a preset leaves out from kosmeo", () => {
    const preset = resolvePreset({ name: "mine", light: { data: mine, background: "#fafafa" } });
    expect(preset.name).toBe("mine");
    expect(preset.light.data).toEqual(mine);
    expect(preset.light.background).toBe("#fafafa");
    expect(preset.light.surface).toBe(kosmeo.light.surface);
    expect(preset.light.highlight).toBe(kosmeo.light.highlight);
    expect(preset.dark).toEqual(kosmeo.dark);
    expect(preset.shapes).toBeUndefined();
  });

  it("keeps the DOM's tokens in step with the palette it is given, so swatches and nodes agree", () => {
    const preset = resolvePreset({ light: { data: mine, background: "#fafafa" } });
    expect(preset.light.tokens["data-3"]).toBe(mine[2]);
    expect(preset.light.tokens.background).toBe("#fafafa");
    expect(preset.light.tokens.link).toBe(kosmeo.light.tokens.link);
  });

  it("draws with the tokens it is given where it gives no palette field", () => {
    const preset = resolvePreset({ light: { tokens: { link: "#123456", "data-2": "#654321" } } });
    expect(preset.light.highlight).toBe("#123456");
    expect(preset.light.data[1]).toBe("#654321");
    expect(preset.light.tokens.link).toBe("#123456");
  });

  it("gives a copy of a side it leaves out, so changing it leaves kosmeo's preset as it was", () => {
    const preset = resolvePreset({});
    preset.light.data[0] = "#000000";
    preset.light.tokens.background = "#000000";
    expect(kosmeo.light.data[0]).not.toBe("#000000");
    expect(kosmeo.light.tokens.background).not.toBe("#000000");
  });

  it("fills the category slots it leaves out from kosmeo", () => {
    const preset = resolvePreset({ light: { data: ["#111111"] } });
    expect(preset.light.data).toEqual(["#111111", ...kosmeo.light.data.slice(1)]);
  });

  it("takes a palette of each side as grafeo-ui writes them, and gives a full preset back as it is", () => {
    const palette = { ...kosmeo.light, tokens: undefined, background: "#f5f6f9" };
    expect(resolvePreset({ light: palette, dark: palette }).dark.background).toBe("#f5f6f9");
    expect(resolvePreset(PRESETS.print)).toEqual(PRESETS.print);
  });
});

describe("scoped custom properties", () => {
  it("writes a custom preset's own tokens, and kosmeo's for every token it leaves out", () => {
    const vars = cssVariables(resolvePreset({ light: { tokens: { foreground: "#111111" } } }).light, "kv");
    expect(vars["--kv-foreground"]).toBe("#111111");
    // the trap a partial preset sets: inside the kit, kosmeo's value beats an app's own :root value for this name
    expect(vars["--kv-border"]).toBe(kosmeo.light.tokens.border);
    expect(Object.keys(vars)).toHaveLength(Object.keys(kosmeo.light.tokens).length);
  });

  it("writes every token a preset holds, the kit's own or not", () => {
    // grafeo's preset carries tokens the kit doesn't draw with (font-ui, radius-box); they must reach the kit's root
    const tokens = { "font-ui": "Inter, sans-serif", "radius-box": "6px" };
    const vars = cssVariables(resolvePreset({ dark: { tokens } }).dark, "gu");
    expect(vars["--gu-font-ui"]).toBe("Inter, sans-serif");
    expect(vars["--gu-radius-box"]).toBe("6px");
  });
});
