import { readFileSync } from "node:fs";
import path from "node:path";
import { ShaderLib } from "three";
import { describe, expect, it } from "vitest";
import { applyInk, INK_FILL, inkFragment } from "../../src/graph3d/ink.js";

// The 3D nodes take the 2D look through ink.ts, shared byte for byte with the anywidgets
describe("ink", () => {
  it("the installed three.js Phong shader has the three anchors ink.ts hooks into", () => {
    const fragment = ShaderLib.phong.fragmentShader;
    for (const anchor of ["#include <common>", "#include <color_fragment>", "#include <opaque_fragment>"]) {
      expect(fragment, anchor).toContain(anchor);
    }
    const inked = inkFragment(fragment);
    expect(inked).toContain("uniform vec3 uInkBackground;");
    expect(inked).toContain("diffuseColor.rgb = inkFill;");
  });

  it("fills at 38%, the same share as a 2D node", () => {
    expect(INK_FILL).toBe(0.38);
    // The 2D fill (model.ts paintGraph) mixes the ring over the stage (the background by default) at the same share
    expect(readFileSync(path.resolve(import.meta.dirname, "../../src/graph/model.ts"), "utf8")).toMatch(/mixOver\(ring, stage, 0\.38\)/);
  });

  it("wires one shared background uniform into every inked material", () => {
    const background = { value: "bg" };
    const material = { onBeforeCompile: (shader: unknown) => void shader, customProgramCacheKey: () => "" };
    applyInk(material, background);
    const shader = { uniforms: {} as Record<string, { value: unknown }>, fragmentShader: ShaderLib.phong.fragmentShader };
    material.onBeforeCompile(shader);
    expect(shader.uniforms.uInkBackground).toBe(background);
    expect(shader.uniforms.uInkFill.value).toBe(INK_FILL);
  });

  it("refuses a shader without the anchors", () => {
    expect(() => inkFragment("void main() {}")).toThrow(/has no #include <\w+> to hook into/);
  });
});
