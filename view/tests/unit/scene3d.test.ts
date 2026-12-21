import { BackSide, Color, InstancedMesh, LineSegments, Matrix4, Mesh, Scene, type BufferGeometry, type Material, type Object3D } from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { afterEach, describe, expect, it, vi } from "vitest";

// jsdom has no WebGL: three.js stays real, but its renderer is a stand-in that records what it was asked to do
const gl = vi.hoisted(() => ({ renderers: [] as { dispose: ReturnType<typeof vi.fn>; forceContextLoss: ReturnType<typeof vi.fn> }[] }));
vi.mock("three", async (original) => {
  const real = await original<typeof import("three")>();
  return {
    ...real,
    WebGLRenderer: class {
      domElement = document.createElement("canvas");
      dispose = vi.fn();
      forceContextLoss = vi.fn();
      constructor() {
        gl.renderers.push(this);
      }
      setPixelRatio() {}
      setSize() {}
      render() {}
    },
  };
});

import type { Globe } from "../../src/location/places.js";
import { DARK } from "../../src/theme/palette.js";

const { createScene3D } = await import("../../src/graph3d/scene3d.js");

afterEach(() => {
  gl.renderers = [];
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** A scene of three nodes and one edge, and the three.js scene it built (caught as it is filled). */
function setup(options: { floats?: () => { left: number; top: number; right: number; bottom: number }[]; globe?: Globe } = {}) {
  const added: Object3D[] = [];
  const add = Scene.prototype.add;
  vi.spyOn(Scene.prototype, "add").mockImplementation(function (this: Scene, ...objects: Object3D[]) {
    added.push(...objects);
    return add.apply(this, objects);
  });
  const stage = document.createElement("div");
  const labels = document.createElement("div");
  document.body.append(stage, labels);
  const nodes = ["a", "b", "c"].map((id) => ({ id, label: id.toUpperCase(), size: 8, color: "#718bd3" }));
  const given = new Map<string, [number, number, number]>([
    ["a", [0, 0, 0]],
    ["b", [10, 0, 0]],
    ["c", [0, 10, 5]],
  ]);
  const scene = createScene3D(stage, labels, nodes, [["a", "b"]], { reducedMotion: true, onPick: () => {}, given, ...options });
  scene.setPositions(given);
  const halo = added.find((o): o is Mesh => o instanceof Mesh && (o.material as Material).side === BackSide)!;
  const lines = added.find((o): o is LineSegments => o instanceof LineSegments && o.renderOrder === 0)!;
  const litLines = added.find((o): o is LineSegments => o instanceof LineSegments && o.renderOrder === 1)!;
  // Every geometry and material in the scene, each once
  const geometries = new Set<BufferGeometry>();
  const materials = new Set<Material>();
  for (const root of added) {
    root.traverse((o) => {
      const drawn = o as Partial<Mesh>;
      if (drawn.geometry) geometries.add(drawn.geometry as BufferGeometry);
      if (drawn.material) for (const m of [drawn.material].flat() as Material[]) materials.add(m);
    });
  }
  const node = added.find((o): o is Mesh => o instanceof Mesh && o !== halo)!;
  return { scene, halo, lines, litLines, labels, stage, geometries, materials, node, added };
}

describe("the 3D scene", () => {
  it("rings the selected node with a halo that follows the selection, and none without one", () => {
    const { scene, halo, node } = setup();
    expect(halo.visible).toBe(false);
    scene.select("b");
    expect(halo.visible).toBe(true);
    expect(halo.position.toArray()).toEqual([10, 0, 0]);
    scene.select("c");
    expect(halo.position.toArray()).toEqual([0, 10, 5]);
    // Larger than the sphere it rings: c's instance scale in the node mesh
    const sphere = new Matrix4();
    (node as InstancedMesh).getMatrixAt(2, sphere);
    expect(halo.scale.x).toBeGreaterThan(sphere.getMaxScaleOnAxis());
    scene.select(null);
    expect(halo.visible).toBe(false);
    scene.dispose();
  });

  it("rings each selected node, and a match (the path) lights its own nodes and relationships in place of the selection's", () => {
    const { scene, added, litLines, node } = setup();
    scene.paint(
      ["a", "b", "c"].map((id) => ({ id, label: id.toUpperCase(), size: 8, color: "#718bd3" })),
      DARK,
    );
    const halos = () => added.filter((o): o is Mesh => o instanceof Mesh && (o.material as Material).side === BackSide && o.visible);
    scene.select(["a", "c"]);
    expect(halos().map((h) => h.position.toArray())).toEqual([
      [0, 0, 0],
      [0, 10, 5],
    ]);
    scene.select("a");
    expect(halos().map((h) => h.position.toArray())).toEqual([[0, 0, 0]]);
    // a's relationship to b is lit, and b, its neighbour, drawn whole
    const litCount = () => litLines.geometry.getAttribute("position").count / 2;
    const colourOf = (i: number) => (node as InstancedMesh).getColorAt(i, new Color()).getHexString();
    expect(litCount()).toBe(1);
    const whole = colourOf(1);
    // A match of a alone: no relationship lit, and b dims as the rest
    scene.light({ nodes: ["a"], edges: [] });
    expect(litCount()).toBe(0);
    expect(colourOf(1)).not.toBe(whole);
    scene.light({ nodes: ["a", "b"], edges: [0] });
    expect(litCount()).toBe(1);
    expect(colourOf(1)).toBe(whole);
    scene.light(null);
    scene.select(null);
    expect(halos()).toEqual([]);
    scene.dispose();
  });

  it("draws the selected node's relationships over the others, not under them", () => {
    const { scene, lines, litLines } = setup();

    scene.select("a");

    // three.js draws every opaque object before the first transparent one, and each kind by its render order
    expect((litLines.material as Material).transparent).toBe((lines.material as Material).transparent);
    expect(litLines.renderOrder).toBeGreaterThan(lines.renderOrder);
    scene.dispose();
  });

  it("Edges and Labels toggle the lines and the caption layer", () => {
    const { scene, lines, labels } = setup();
    expect([lines.visible, labels.hidden]).toEqual([true, false]);
    scene.show({ edges: false, labels: false });
    expect([lines.visible, labels.hidden]).toEqual([false, true]);
    scene.show({ edges: true, labels: true });
    expect([lines.visible, labels.hidden]).toEqual([true, false]);
    scene.dispose();
  });

  it("names the node under a mouse, also with the captions off, until the pointer leaves or Escape hides it", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(400);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(300);
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 400, 300));
    const { scene, stage, labels } = setup();
    scene.show({ edges: true, labels: false });
    const canvas = stage.querySelector("canvas")!;
    const names = labels.nextElementSibling!;
    const shown = () => [...names.querySelectorAll("span")].filter((s) => s.style.visibility !== "hidden").map((s) => s.textContent);
    const move = (x: number, y: number, pointerType = "mouse") =>
      canvas.dispatchEvent(Object.assign(new MouseEvent("pointermove", { clientX: x, clientY: y }), { pointerType }));
    // a is at the target, the middle of the stage
    scene.orbit(0, 0);
    move(200, 150);
    await vi.waitFor(() => expect(shown()).toEqual(["A"]));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await vi.waitFor(() => expect(shown()).toEqual([]));
    move(200, 151);
    await vi.waitFor(() => expect(shown()).toEqual(["A"]));
    move(5, 5);
    await vi.waitFor(() => expect(shown()).toEqual([]));
    // A finger has no hover
    move(200, 150, "touch");
    await new Promise((done) => setTimeout(done, 50));
    expect(shown()).toEqual([]);
    scene.dispose();
    expect(names.isConnected).toBe(false);
  });

  it("rings and names the keyboard cursor's node, and reveals one off the stage or under a float", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(400);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(300);
    const over = [{ left: 150, top: 0, right: 250, bottom: 200 }];
    const { scene, labels } = setup({ floats: () => over });
    const names = labels.nextElementSibling!;
    const ring = names.querySelector<HTMLElement>(".gu-graph3d-cursor")!;
    expect(ring.hidden).toBe(true);
    scene.cursor("a");
    await vi.waitFor(() => expect(ring.hidden).toBe(false));
    expect([...names.querySelectorAll("span")].filter((s) => s.style.visibility !== "hidden").map((s) => s.textContent)).toEqual(["A"]);
    // a, at the target, is in the middle of the stage: under the float, so the view pans until it is clear
    const before = scene.camera();
    scene.reveal("a", false);
    const at = scene.screen().get("a")!;
    expect(at.x < 150 || at.x > 250 || at.y > 200).toBe(true);
    expect(at.x > 0 && at.x < 400 && at.y > 0 && at.y < 300).toBe(true);
    // A pan: the view's direction and distance stay
    const way = (c: ReturnType<typeof scene.camera>) => c.position.map((p, i) => p - c.target[i]);
    way(scene.camera()).forEach((d, i) => expect(d).toBeCloseTo(way(before)[i], 9));
    // In full view already: nothing moves
    const now = scene.camera();
    scene.reveal("a", false);
    expect(scene.camera()).toEqual(now);
    scene.cursor(null);
    await vi.waitFor(() => expect(ring.hidden).toBe(true));
    scene.dispose();
  });

  it("dispose frees every geometry and material in the scene, the renderer and its context, and stops everything it started", () => {
    const frames = vi.fn();
    vi.stubGlobal("cancelAnimationFrame", frames);
    const observers: { disconnect: ReturnType<typeof vi.fn> }[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        disconnect = vi.fn();
        constructor() {
          observers.push(this);
        }
        observe() {}
      },
    );
    const controls = vi.spyOn(OrbitControls.prototype, "dispose");
    // Every listener put on a canvas, and every one taken off, by type and handler
    const on: [string, unknown][] = [];
    const off: [string, unknown][] = [];
    const add = HTMLCanvasElement.prototype.addEventListener;
    const remove = HTMLCanvasElement.prototype.removeEventListener;
    vi.spyOn(HTMLCanvasElement.prototype, "addEventListener").mockImplementation(function (this: HTMLCanvasElement, ...args: Parameters<typeof add>) {
      on.push([args[0], args[1]]);
      return add.apply(this, args);
    });
    vi.spyOn(HTMLCanvasElement.prototype, "removeEventListener").mockImplementation(function (this: HTMLCanvasElement, ...args: Parameters<typeof remove>) {
      off.push([args[0], args[1]]);
      return remove.apply(this, args);
    });
    const { scene, stage, labels, geometries, materials } = setup();
    const freed = [...geometries, ...materials].map((item) => vi.spyOn(item, "dispose"));
    expect(geometries.size).toBeGreaterThanOrEqual(2);
    // The nodes', the edges', a hide's derived relationships', the selection's edges' and the halo's
    expect(materials.size).toBe(5);
    expect(labels.children).toHaveLength(3);
    scene.dispose();
    for (const spy of freed) expect(spy).toHaveBeenCalled();
    expect(gl.renderers[0].dispose).toHaveBeenCalledOnce();
    expect(gl.renderers[0].forceContextLoss).toHaveBeenCalledOnce();
    expect(frames).toHaveBeenCalled();
    expect(observers).toHaveLength(1);
    expect(observers[0].disconnect).toHaveBeenCalledOnce();
    // The scene's own pointer and wheel handlers, and OrbitControls' too: each one put on comes off
    expect(on.length).toBeGreaterThanOrEqual(4);
    for (const [type, fn] of on)
      expect(
        off.some(([t, f]) => t === type && f === fn),
        type,
      ).toBe(true);
    expect(controls).toHaveBeenCalledOnce();
    expect(stage.querySelector("canvas")).toBeNull();
    expect(labels.children).toHaveLength(0);
  });
});

describe("the globe", () => {
  // Radius 10 around (0, 0, -10): the fixture's a and b are in front, on or above the ground
  const globe: Globe = { centre: [0, 0, -10], radius: 10, facing: [0, 0, 1] };
  const FAR: [number, number, number] = [0, 0, -20];

  /** The scene with node c on the far side of the globe, on an 800 by 600 stage. */
  function onGlobe() {
    vi.spyOn(HTMLCanvasElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLCanvasElement.prototype, "clientHeight", "get").mockReturnValue(600);
    const made = setup({ globe });
    made.scene.setPositions(new Map([["c", FAR]]));
    made.scene.fit(false);
    return made;
  }

  it("takes a node on its far side out of view, for captions, the pointer and the arrow keys", () => {
    const { scene } = onGlobe();

    expect([...scene.screen().keys()]).toEqual(["a", "b"]);
    scene.dispose();
  });

  it("turns to a node on its far side to reveal it", () => {
    const { scene } = onGlobe();

    scene.reveal("c", true);
    // The camera turns to its target on a frame, or on an orbit of nothing
    scene.orbit(0, 0);

    expect([...scene.screen().keys()]).toContain("c");
    expect(scene.camera().target).toEqual(FAR);
    scene.dispose();
  });

  it("draws a relationship over the ground, not through it", () => {
    const { scene, lines } = setup({ globe });
    scene.setPositions(
      new Map([
        ["a", [0, 0, 0]],
        ["b", [10, 0, -10]],
      ]),
    );

    const at = lines.geometry.getAttribute("position");
    const heights = Array.from({ length: at.count }, (_, i) => Math.hypot(at.getX(i), at.getY(i), at.getZ(i) + 10));
    expect(Math.min(...heights)).toBeCloseTo(10, 4);
    expect(Math.max(...heights)).toBeGreaterThan(11);
    scene.dispose();
  });

  it("starts above the nodes", () => {
    const { scene } = setup({ globe: { ...globe, facing: [0, 1, 0] } });

    expect(scene.camera().position[1]).toBeGreaterThan(scene.camera().position[2]);
    scene.dispose();
  });

  it("is freed with the scene", () => {
    const { scene, geometries, materials } = setup({ globe });
    const freed = [...geometries, ...materials].map((one) => vi.spyOn(one, "dispose"));

    scene.dispose();

    for (const dispose of freed) expect(dispose).toHaveBeenCalled();
  });
});
