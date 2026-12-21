import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, expectTypeOf, it } from "vitest";
import type { LayoutName } from "../../src/index.js";
import { HIDE_PRESETS, hideFor, LOCATED_LAYOUTS, locatedLayout, PRESET_NAMES, THREE_D_NAMES, threeDName, twoDName } from "../../src/graph3d/names.js";

type Kosmeo = typeof import("kosmeo");
let kosmeo: Kosmeo;
beforeAll(async () => {
  kosmeo = await import("kosmeo");
  const wasm = readFileSync(path.resolve(import.meta.dirname, "../../../node_modules/kosmeo/asset/kosmeo_bg.wasm"));
  await kosmeo.default({ module_or_path: wasm });
});

/** kosmeo's 3D positions for `preset` on a small tree with a cycle, from a fixed seed. */
function lay(preset: string, threeD: boolean): number[] {
  const options = new kosmeo.Options();
  try {
    options.preset = preset;
    options.seed = 1;
    if (threeD) options.dimensions = 3;
    const layout = new kosmeo.Layout(8, [0, 1, 0, 2, 1, 3, 1, 4, 2, 5, 2, 6, 6, 7, 7, 5], options);
    while (!layout.step(50));
    const out = [...layout.positions()];
    layout.free();
    return out;
  } finally {
    options.free();
  }
}

describe("kosmeo's presets as layout names", () => {
  it("takes every one of kosmeo's twelve standard layouts", () => {
    expect(PRESET_NAMES).toHaveLength(12);
    expectTypeOf<(typeof PRESET_NAMES)[number]["name"]>().toExtend<LayoutName>();
    expectTypeOf<"springs" | "focus" | "grouped">().toExtend<LayoutName>();
  });
});

describe("a layout's 3D name", () => {
  it("maps both ways, and leaves a name without another as it is", () => {
    expect(threeDName("tree")).toBe("cone");
    expect(twoDName("cone")).toBe("tree");
    expect(threeDName("classic")).toBe("classic");
    expect(twoDName("classic")).toBe("classic");
    for (const [two, three] of Object.entries(THREE_D_NAMES)) {
      expect(twoDName(threeDName(two))).toBe(two);
      expect(three).not.toBe(two);
    }
  });

  it("is kosmeo's list, preset for preset", () => {
    expect(PRESET_NAMES).toEqual(kosmeo.presetNames());
  });

  it("gives kosmeo's 3D name for each preset", () => {
    for (const { name } of PRESET_NAMES) expect(threeDName(name)).toBe(kosmeo.layoutName(name, 3));
  });

  it("is kosmeo's: each 3D name lays out as its 2D layout does in 3D", () => {
    for (const [two, three] of Object.entries(THREE_D_NAMES)) expect(lay(three, false), `${three} is ${two} in 3D`).toEqual(lay(two, true));
  });
});

describe("the presets that take hide", () => {
  it("are kosmeo's force presets: the others place by structure and refuse it", () => {
    expect([...HIDE_PRESETS].sort()).toEqual(["classic", "kosmeo", "multilevel", "springs", "stress"]);
  });

  it("keeps hide for one of them, by its 2D or 3D name, and drops it for the others", () => {
    expect(hideFor("multilevel", "auto")).toBe("auto");
    expect(hideFor("classic", { node: "City" })).toEqual({ node: "City" });
    for (const preset of ["tree", "cone", "radial", "onion", "focus", "grouped", "circle", "balloon", "layered"]) expect(hideFor(preset, "auto"), preset).toBeNull();
    expect(hideFor("stress", null)).toBeNull();
    // the view's own layouts take their layers from the app (showLayers), not from kosmeo
    expect(hideFor("circular", "auto")).toBe("auto");
  });
});

describe("the layouts that hold located nodes", () => {
  it("are classic, multilevel and stress, in 2D and 3D; the others draw with classic", () => {
    expect(LOCATED_LAYOUTS).toEqual({ classic: ["2d", "3d"], multilevel: ["2d", "3d"], stress: ["2d", "3d"] });
    expect([locatedLayout("stress", "2d"), locatedLayout("multilevel", "2d"), locatedLayout("stress", "3d")]).toEqual(["stress", "multilevel", "stress"]);
    expect([locatedLayout("tree", "2d"), locatedLayout("cone", "3d"), locatedLayout("kosmeo", "2d")]).toEqual(["classic", "classic", "classic"]);
  });

  it("keep a pinned node where it was, to the bit, in the engine of this tree", () => {
    for (const [name, dimensions] of Object.entries(LOCATED_LAYOUTS)) {
      for (const dimension of dimensions) {
        const k = dimension === "3d" ? 3 : 2;
        // Node 0 pinned far off, the others new
        const previous = new Float32Array(8 * k).fill(Number.NaN);
        previous.set([500.25, -300.5, 200.75].slice(0, k));
        const pinned = new Uint8Array(8);
        pinned[0] = 1;
        const options = new kosmeo.Options();
        try {
          Object.assign(options, { preset: name, dimensions: k, previous, pinned });
          const layout = new kosmeo.Layout(8, [0, 1, 0, 2, 1, 3, 1, 4, 2, 5, 2, 6, 6, 7, 7, 5], options);
          while (!layout.step(50));
          const at = [...layout.positions()];
          layout.free();
          expect(at.slice(0, k), `${name} in ${dimension}`).toEqual([...previous.slice(0, k)]);
          expect(at.every(Number.isFinite), `${name} in ${dimension}`).toBe(true);
        } finally {
          options.free();
        }
      }
    }
  });
});
