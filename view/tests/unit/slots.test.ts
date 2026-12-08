import { describe, expect, it } from "vitest";
import { CategoryRegistry, countBy, mixOver, SLOTS } from "../../src/index.js";
import { DARK, LIGHT } from "../../src/theme/palette.js";

const counts = (o: Record<string, number>) => new Map(Object.entries(o));

describe("CategoryRegistry", () => {
  it("largest categories take slots 1 to 8, ties by name", () => {
    const r = new CategoryRegistry();
    r.assign(counts({ b: 5, a: 5, c: 9, d: 1 }));
    expect(r.slot("c")).toBe(0);
    expect(r.slot("a")).toBe(1);
    expect(r.slot("b")).toBe(2);
    expect(r.slot("d")).toBe(3);
  });

  it("ninth category is Other", () => {
    const r = new CategoryRegistry();
    const o: Record<string, number> = {};
    for (let i = 0; i < 9; i++) o[`c${i}`] = 100 - i;
    r.assign(counts(o));
    expect(SLOTS).toBe(8);
    expect(r.slot("c8")).toBeNull();
    expect(r.colorFor("c8", DARK)).toBe(DARK.other);
    expect(r.colorFor(null, DARK)).toBe(DARK.other);
  });

  it("a category keeps its slot across later assigns", () => {
    const r = new CategoryRegistry();
    r.assign(counts({ a: 1 }));
    r.assign(counts({ b: 50, a: 1 }));
    expect(r.slot("a")).toBe(0);
    expect(r.slot("b")).toBe(1);
  });

  it("a freed slot is not reused", () => {
    const r = new CategoryRegistry();
    r.assign(counts({ a: 1 }));
    r.assign(counts({ b: 1 })); // a is gone from this batch
    expect(r.slot("a")).toBe(0);
    expect(r.slot("b")).toBe(1);
  });

  it("colorFor uses the theme colour for the same slot", () => {
    const r = new CategoryRegistry();
    r.assign(counts({ a: 2, b: 1 }));
    expect(r.colorFor("a", DARK)).toBe(DARK.data[0]);
    expect(r.colorFor("a", LIGHT)).toBe(LIGHT.data[0]);
    expect(r.colorFor("b", LIGHT)).toBe(LIGHT.data[1]);
    expect(r.colorFor("a", DARK)).not.toBe(r.colorFor("a", LIGHT));
  });
});

describe("countBy and mixOver", () => {
  it("countBy skips items without a key", () => {
    expect([...countBy(["a", "b", "a", ""], (s) => s || undefined)]).toEqual([
      ["a", 2],
      ["b", 1],
    ]);
  });

  it("mixOver of red at 38% over white is #ff9e9e", () => {
    expect(mixOver("#ff0000", "#ffffff", 0.38)).toBe("#ff9e9e");
  });

  it("reads rgb() and short hex, and returns anything else unchanged", () => {
    expect(mixOver("rgb(255, 0, 0)", "#fff", 0.38)).toBe("#ff9e9e");
    expect(mixOver("red", "#ffffff", 0.38)).toBe("red");
  });
});
