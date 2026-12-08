import { describe, expect, it } from "vitest";
import { toJson } from "../../src/graph/json.js";

describe("toJson", () => {
  it("writes a bigint as its digits, nested too", () => {
    expect(toJson({ ids: [1n, 2n] })).toBe('{"ids":["1","2"]}');
  });

  it("a circular value falls back to its string form instead of throwing", () => {
    const loop: Record<string, unknown> = {};
    loop.self = loop;
    expect(() => toJson(loop)).not.toThrow();
    expect(toJson(loop)).toBe("[object Object]");
  });

  it("a circular object without a prototype never throws either", () => {
    const loop = Object.create(null) as Record<string, unknown>;
    loop.self = loop;
    expect(() => toJson(loop)).not.toThrow();
    expect(toJson(loop)).toBe("[object Object]");
  });
});

describe("toJson of engine vectors", () => {
  it("writes a Float32Array or Float64Array as a JSON array, nested too", () => {
    const pretty = toJson({ v: new Float32Array([0.5]) }, 2);
    expect(pretty).toContain('"v": [');
    expect(JSON.parse(pretty)).toEqual({ v: [0.5] });
    expect(toJson({ v: new Float32Array([0.5, 0.25]) })).toBe('{"v":[0.5,0.25]}');
    expect(toJson(new Float64Array([0.1, 2]))).toBe("[0.1,2]");
  });

  it("writes each float32 as its shortest decimal, not its widened float64", () => {
    expect(toJson(new Float32Array([0.1, -1.5, 1e-7]))).toBe("[0.1,-1.5,1e-7]");
  });
});
