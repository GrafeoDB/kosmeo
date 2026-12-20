import { describe, expect, it } from "vitest";
import {
  DEFAULT_CAMERA,
  FRAME_MAX_ZOOM,
  fitBox,
  fitCamera,
  frameCamera,
  panTo,
  type FitView,
  type Float,
  type Rect,
  revealTarget,
  viewBoxFrame,
} from "../../src/graph/fit.js";

/** A stage whose framed graph [0, 1] maps linearly onto it, like Sigma's at ratio 1 (y points down on screen). */
function stage(width: number, height: number, nodes: [number, number][], size = 6): FitView {
  return {
    width,
    height,
    nodes: nodes.map(([x, y]) => ({ x, y, size })),
    framedToViewport: (p, c) => ({ x: width / 2 + ((p.x - c.x) * width) / c.ratio, y: height / 2 - ((p.y - c.y) * height) / c.ratio }),
    viewportToFramed: (v, c) => ({ x: c.x + ((v.x - width / 2) * c.ratio) / width, y: c.y - ((v.y - height / 2) * c.ratio) / height }),
  };
}

/** Each node's drawn box under a camera. */
function boxes(view: FitView, camera: typeof DEFAULT_CAMERA): Rect[] {
  return view.nodes.map((n) => {
    const p = view.framedToViewport(n, camera);
    const r = n.size / camera.ratio;
    return { left: p.x - r, top: p.y - r, right: p.x + r, bottom: p.y + r };
  });
}

const clearOf = (b: Rect, l: Rect) => b.right <= l.left || b.left >= l.right || b.bottom <= l.top || b.top >= l.bottom;

// A grid of nodes over the whole framed graph, so the bottom-left corner has nodes
const GRID: [number, number][] = [];
for (let i = 0; i <= 10; i++) for (let j = 0; j <= 10; j++) GRID.push([0.05 + 0.09 * i, 0.05 + 0.09 * j]);

const legendAt = (r: Rect): Float => ({ ...r, edge: "bottom", side: "left" });
const toolsAt = (r: Rect): Float => ({ ...r, edge: "top", side: "right" });

describe("fitCamera", () => {
  it("is Sigma's own fit without a legend", () => {
    expect(fitCamera(stage(800, 600, GRID), [])).toEqual(DEFAULT_CAMERA);
  });

  it("is Sigma's own fit when no node is under the legend", () => {
    // All nodes in the top half; the legend sits at the bottom left
    const top: [number, number][] = GRID.filter(([, y]) => y > 0.6);
    expect(fitCamera(stage(800, 600, top), [legendAt({ left: 12, top: 480, right: 162, bottom: 588 })])).toEqual(DEFAULT_CAMERA);
  });

  for (const [name, width, height, legend] of [
    ["phone portrait", 390, 844, { left: 12, top: 726, right: 162, bottom: 832 }],
    ["desktop", 1100, 620, { left: 12, top: 500, right: 172, bottom: 608 }],
    ["wide strip", 1200, 300, { left: 12, top: 190, right: 162, bottom: 288 }],
  ] as const) {
    it(`${name}: no node is under the legend afterwards, and every node stays in the stage`, () => {
      const view = stage(width, height, GRID);
      const camera = fitCamera(view, [legendAt(legend)]);
      expect(camera.ratio).toBeGreaterThan(1);
      for (const b of boxes(view, camera)) {
        expect(clearOf(b, legend)).toBe(true);
        expect(b.left).toBeGreaterThanOrEqual(-0.5);
        expect(b.top).toBeGreaterThanOrEqual(-0.5);
        expect(b.right).toBeLessThanOrEqual(width + 0.5);
        expect(b.bottom).toBeLessThanOrEqual(height + 0.5);
      }
    });
  }

  it("takes the side that costs less: above the legend on a phone, beside it on a wide strip", () => {
    const phone = stage(390, 844, GRID);
    const above = fitCamera(phone, [legendAt({ left: 12, top: 726, right: 162, bottom: 832 })]);
    // Above: the graph shifts up (its centre's framed y rises) and stays centred across
    expect(above.y).toBeLessThan(0.5);
    expect(above.x).toBeCloseTo(0.5, 5);
    const strip = stage(1200, 300, GRID);
    const beside = fitCamera(strip, [legendAt({ left: 12, top: 190, right: 162, bottom: 288 })]);
    expect(beside.x).toBeLessThan(0.5);
    expect(beside.y).toBeCloseTo(0.5, 5);
  });

  for (const [name, width, height, floats] of [
    // The app's tools at the top right, the legend at the bottom left
    [
      "desktop, tools and legend",
      1100,
      620,
      [legendAt({ left: 12, top: 500, right: 172, bottom: 608 }), toolsAt({ left: 800, top: 12, right: 1088, bottom: 46 })],
    ],
    // Below 600px the tools are a band under the view switch, across most of the stage
    [
      "phone, the tools' band and the legend",
      390,
      844,
      [legendAt({ left: 12, top: 726, right: 162, bottom: 832 }), toolsAt({ left: 60, top: 52, right: 378, bottom: 96 })],
    ],
  ] as const) {
    it(`${name}: no node is under either float, and every node stays in the stage`, () => {
      const view = stage(width, height, GRID);
      const camera = fitCamera(view, [...floats]);
      expect(camera.ratio).toBeGreaterThan(1);
      for (const b of boxes(view, camera)) {
        for (const f of floats) expect(clearOf(b, f)).toBe(true);
        expect(b.left).toBeGreaterThanOrEqual(-0.5);
        expect(b.top).toBeGreaterThanOrEqual(-0.5);
        expect(b.right).toBeLessThanOrEqual(width + 0.5);
        expect(b.bottom).toBeLessThanOrEqual(height + 0.5);
      }
    });
  }

  it("a legend a drawer lifted into the stage's upper half still has the graph above it or beside it, never under it", () => {
    // A phone stage whose bottom 460px a drawer covers: the legend sits just above the drawer
    const view = stage(390, 844, GRID);
    const legend = { left: 12, top: 270, right: 162, bottom: 372 };
    const camera = fitCamera(view, [legendAt(legend)]);
    for (const b of boxes(view, camera)) expect(b.bottom <= legend.top || b.left >= legend.right, JSON.stringify(b)).toBe(true);
  });

  /** Each node's box with its caption on the right and on the left: the caption keeps its pixel size at any zoom. */
  function captioned(view: FitView, camera: typeof DEFAULT_CAMERA): { right: Rect; left: Rect }[] {
    return view.nodes.map((n) => {
      const p = view.framedToViewport(n, camera);
      const r = n.size / camera.ratio;
      // The caption's box as the label placement draws it: 6px from the node, 14px tall
      const c = n.caption === undefined ? { width: 0, height: 0 } : { width: 6 + n.caption, height: 14 };
      const top = Math.min(p.y - r, p.y - c.height / 2);
      const bottom = Math.max(p.y + r, p.y + c.height / 2);
      return { right: { left: p.x - r, top, right: p.x + r + c.width, bottom }, left: { left: p.x - r - c.width, top, right: p.x + r, bottom } };
    });
  }
  const withCaptions = (view: FitView, width: number): FitView => ({ ...view, nodes: view.nodes.map((n, i) => ({ ...n, caption: width, id: `n${i}` })) });
  const inside = (b: Rect, width: number, height: number, floats: readonly Rect[]) =>
    b.left >= -0.5 && b.top >= -0.5 && b.right <= width + 0.5 && b.bottom <= height + 0.5 && floats.every((f) => clearOf(b, f));

  for (const [name, width, height, floats] of [
    ["a phone with the legend", 390, 844, [legendAt({ left: 12, top: 726, right: 162, bottom: 832 })]],
    [
      "a desktop with tools and legend",
      1100,
      620,
      [legendAt({ left: 12, top: 500, right: 172, bottom: 608 }), toolsAt({ left: 800, top: 12, right: 1088, bottom: 46 })],
    ],
  ] as const) {
    it(`${name}: after the fit every caption fits on its right or its left, inside the stage and clear of the floats`, () => {
      const view = withCaptions(stage(width, height, GRID), 120);
      const camera = fitCamera(view, [...floats]);
      expect(camera).not.toEqual(DEFAULT_CAMERA);
      for (const b of captioned(view, camera))
        expect(inside(b.right, width, height, floats) || inside(b.left, width, height, floats), JSON.stringify(b)).toBe(true);
    });
  }

  it("a caption past the right edge that fits on the left keeps Sigma's own fit", () => {
    // Nodes at both edges: those at the right edge take their labels left, into the empty middle
    const edges: [number, number][] = GRID.filter(([x]) => x < 0.1 || x > 0.9);
    expect(fitCamera(withCaptions(stage(800, 600, edges), 120), [])).toEqual(DEFAULT_CAMERA);
  });

  it("captions already inside the stage keep Sigma's own fit", () => {
    const left: [number, number][] = GRID.filter(([x]) => x < 0.5);
    expect(fitCamera(withCaptions(stage(800, 600, left), 50), [])).toEqual(DEFAULT_CAMERA);
  });

  it("a caption that only overhangs the bottom makes room for its half height there", () => {
    // One node near the bottom: its 4px radius fits, half of its caption's 14px height does not
    const view: FitView = {
      ...stage(800, 600, []),
      nodes: [
        { x: 0.2, y: 0.5, size: 6 },
        { x: 0.3, y: 0.0075, size: 4, caption: 10 },
      ],
    };
    const camera = fitCamera(view, []);
    for (const b of captioned(view, camera)) expect(b.right.bottom).toBeLessThanOrEqual(600.5);
  });

  it("a stage whose bottom a drawer covers keeps every node above the drawer, with Sigma's padding on every side", () => {
    // The stage maps the graph onto 844px; 48px of it are under a folded drawer
    const view = stage(390, 844, GRID);
    const pad = Math.min(...boxes(view, DEFAULT_CAMERA).map((b) => Math.min(b.left, b.top, 390 - b.right, 844 - b.bottom)));
    expect(pad).toBeGreaterThan(4);
    const camera = fitCamera({ ...view, cover: 48 }, []);
    const drawn = boxes(view, camera);
    expect(Math.min(...drawn.map((b) => b.top))).toBeGreaterThanOrEqual(pad - 0.5);
    expect(Math.max(...drawn.map((b) => b.bottom))).toBeLessThanOrEqual(844 - 48 - pad + 0.5);
    expect(Math.min(...drawn.map((b) => b.left))).toBeGreaterThanOrEqual(pad - 0.5);
    expect(Math.max(...drawn.map((b) => b.right))).toBeLessThanOrEqual(390 - pad + 0.5);
  });

  it("a caption crowded on its right by a node, and short of room on its left, gets room on the left", () => {
    // A at the left edge with a 60px caption; B right beside it, where A's caption would go
    const view: FitView = {
      ...stage(800, 600, []),
      nodes: [
        { x: 0.03, y: 0.5, size: 6, caption: 54, id: "a" },
        { x: 0.03 + 30 / 800, y: 0.5, size: 6, caption: 54, id: "b" },
        { x: 0.9, y: 0.2, size: 6 },
      ],
    };
    const camera = fitCamera(view, []);
    expect(camera).not.toEqual(DEFAULT_CAMERA);
    const a = view.framedToViewport(view.nodes[0], camera);
    expect(a.x - 6 / camera.ratio - 60).toBeGreaterThanOrEqual(-0.5);
  });

  it("captions that would shrink the graph past 85% of its size give way, the widest first", () => {
    // Wide captions at both edges, each crowded on its inner side by a node beside it: room for both would halve the graph
    const cap = 144;
    const view: FitView = {
      ...stage(390, 844, []),
      nodes: [
        { x: 0.04, y: 0.5, size: 6, caption: cap, id: "a" },
        { x: 0.04 + 20 / 390, y: 0.5, size: 6 },
        { x: 0.96, y: 0.4, size: 6, caption: cap, id: "c" },
        { x: 0.96 - 20 / 390, y: 0.4, size: 6 },
      ],
    };
    const camera = fitCamera(view, []);
    expect(camera.ratio).toBeLessThanOrEqual(1 / 0.85 + 1e-9);
  });

  it("on a short stage the graph keeps at least 85% of its caption-free size; captions that would cost more give way", () => {
    // About 20 nodes spread over a desktop stage, each caption free at Sigma's own fit; a drawer leaves 150px above it
    const spread: [number, number][] = [];
    for (let i = 0; i < 5; i++) for (let j = 0; j < 4; j++) spread.push([0.1 + 0.2 * i, 0.15 + 0.23 * j]);
    const view = { ...stage(900, 400, spread), cover: 250 };
    const bare = fitCamera(view, []);
    const camera = fitCamera(withCaptions(view, 60), []);
    expect(camera.ratio).toBeLessThanOrEqual(bare.ratio / 0.85 + 1e-9);
  });

  it("a caption within 2px of the drawer's edge needs room, as the placement keeps that gap from the drawer", () => {
    // 600px stage, a 100px drawer: the caption's 14px box ends 1px above the drawer
    const view: FitView = { ...stage(800, 600, []), cover: 100, nodes: [{ x: 0.3, y: 0.5 - (492 - 300) / 600, size: 4, caption: 40, id: "a" }] };
    expect(fitCamera(view, [])).not.toEqual(DEFAULT_CAMERA);
  });

  it("when every forced room gives way and nothing else needs room, it is Sigma's own fit", () => {
    // One node whose name is wider than either side of it; the other nodes sit well inside
    const view: FitView = {
      ...stage(800, 600, []),
      nodes: [
        // Room for it would take the graph to about a fifth of its size
        { x: 0.5, y: 0.5, size: 6, caption: 700, id: "long" },
        // Off centre, so a refit would move the camera
        { x: 0.2, y: 0.3, size: 6 },
        { x: 0.6, y: 0.6, size: 6 },
      ],
    };
    expect(fitCamera(view, [])).toEqual(DEFAULT_CAMERA);
  });

  describe("a graph with no width or no height, as 0.3.1 drew it: centred in what shows above a drawer", () => {
    const tools = toolsAt({ left: 880, top: 12, right: 1180, bottom: 46 });
    const legend = legendAt({ left: 12, top: 560, right: 162, bottom: 616 });
    /** Where the nodes' middle shows, and whether every node is inside what shows. */
    const placed = (view: FitView, camera: typeof DEFAULT_CAMERA, visible: number) => {
      const at = view.nodes.map((n) => view.framedToViewport(n, camera));
      const xs = at.map((p) => p.x);
      const ys = at.map((p) => p.y);
      return {
        middle: { x: (Math.min(...xs) + Math.max(...xs)) / 2, y: (Math.min(...ys) + Math.max(...ys)) / 2 },
        inside: at.every((p) => p.x >= 0 && p.x <= view.width && p.y >= 0 && p.y <= visible),
      };
    };
    for (const [name, points] of [
      ["one node", [[0.5, 0.5]]],
      [
        "every node at one point",
        [
          [0.5, 0.5],
          [0.5, 0.5],
          [0.5, 0.5],
        ],
      ],
      [
        "nodes on one vertical line",
        [
          [0.5, 0.1],
          [0.5, 0.5],
          [0.5, 0.9],
        ],
      ],
      [
        "nodes on one horizontal line",
        [
          [0.1, 0.5],
          [0.5, 0.5],
          [0.9, 0.5],
        ],
      ],
    ] as const) {
      for (const cover of [33, 300]) {
        it(`${name}, a ${cover}px drawer: inside what shows and centred in it`, () => {
          const view: FitView = { ...stage(1192, 656, points as unknown as [number, number][]), cover };
          view.nodes = view.nodes.map((n, i) => ({ ...n, caption: 40, id: `n${i}` }));
          const visible = 656 - cover;
          const { middle, inside } = placed(view, fitCamera(view, [tools, legend]), visible);
          expect(inside).toBe(true);
          expect(Math.abs(middle.y - visible / 2)).toBeLessThanOrEqual(3);
          expect(Math.abs(middle.x - 1192 / 2)).toBeLessThanOrEqual(3);
        });
      }
    }

    it("one node whose long caption fits neither side when centred keeps its caption room, the node inside what shows", () => {
      // A phone stage under a 300px drawer: a 200px name beside a centred node would end past the edge
      const view: FitView = { ...stage(390, 844, [[0.5, 0.5]]), cover: 300 };
      view.nodes = [{ ...view.nodes[0], caption: 200, id: "n0" }];
      const camera = fitCamera(view, []);
      const p = view.framedToViewport(view.nodes[0], camera);
      const r = 6 / camera.ratio;
      expect(p.y).toBeGreaterThanOrEqual(0);
      expect(p.y).toBeLessThanOrEqual(844 - 300);
      const right = p.x + r + 6 + 200 <= 390 - 4;
      const left = p.x - r - 6 - 200 >= 4;
      expect(right || left).toBe(true);
    });

    it("one node without a drawer keeps Sigma's own fit, centred", () => {
      const view: FitView = { ...stage(1192, 656, [[0.5, 0.5]]) };
      view.nodes = [{ ...view.nodes[0], caption: 40, id: "n0" }];
      expect(fitCamera(view, [tools, legend])).toEqual(DEFAULT_CAMERA);
    });
  });

  it("a caption that would end on the stage's edge, crowded on its other side, gets room: no cut last glyph", () => {
    // B's caption would end at 798 of 800; A beside it on the left takes that side
    const view: FitView = {
      ...stage(800, 600, []),
      nodes: [
        { x: (798 - 6 - 54 - 6) / 800, y: 0.5, size: 6, caption: 54, id: "b" },
        { x: (798 - 6 - 54 - 6 - 30) / 800, y: 0.5, size: 6, caption: 10, id: "a" },
        { x: 0.2, y: 0.2, size: 6 },
      ],
    };
    const camera = fitCamera(view, []);
    expect(camera).not.toEqual(DEFAULT_CAMERA);
    const b = view.framedToViewport(view.nodes[0], camera);
    expect(b.x + 6 / camera.ratio + 6 + 54).toBeLessThanOrEqual(800 - 4 + 0.5);
  });

  it("caption room counts the edge clearance once: Sigma's padding already keeps the caption off the edge", () => {
    // The same view with a node near the left edge: Sigma's padding is 10px, and the graph is too wide to only pan, so
    // the fit zooms out until B's caption ends 10px from the edge, not 14
    const view: FitView = {
      ...stage(800, 600, []),
      nodes: [
        { x: (798 - 6 - 54 - 6) / 800, y: 0.5, size: 6, caption: 54, id: "b" },
        { x: (798 - 6 - 54 - 6 - 30) / 800, y: 0.5, size: 6, caption: 10, id: "a" },
        { x: 16 / 800, y: 0.2, size: 6 },
      ],
    };
    const camera = fitCamera(view, []);
    expect(camera.ratio).toBeGreaterThan(1);
    const b = view.framedToViewport(view.nodes[0], camera);
    expect(b.x + 6 / camera.ratio + 6 + 54).toBeGreaterThan(800 - 10 - 0.5);
  });

  it("with Sigma's padding under 4px, the caption room still keeps 4px from the stage's sides", () => {
    // A node 2px from the left edge sets the padding at 2px; B's caption still ends 4px from the right edge, not 2
    const view: FitView = {
      ...stage(800, 600, []),
      nodes: [
        { x: (798 - 6 - 54 - 6) / 800, y: 0.5, size: 6, caption: 54, id: "b" },
        { x: (798 - 6 - 54 - 6 - 30) / 800, y: 0.5, size: 6, caption: 10, id: "a" },
        { x: 8 / 800, y: 0.2, size: 6 },
      ],
    };
    const camera = fitCamera(view, []);
    expect(camera.ratio).toBeGreaterThan(1);
    const b = view.framedToViewport(view.nodes[0], camera);
    expect(b.x + 6 / camera.ratio + 6 + 54).toBeLessThanOrEqual(800 - 4 + 0.5);
    const far = view.framedToViewport(view.nodes[2], camera);
    expect(far.x - 6 / camera.ratio).toBeGreaterThanOrEqual(4 - 0.5);
  });

  it("with the tools alone and nodes under them, moves the graph down and keeps it centred across", () => {
    const view = stage(390, 844, GRID);
    const camera = fitCamera(view, [toolsAt({ left: 60, top: 52, right: 378, bottom: 96 })]);
    expect(camera.y).toBeGreaterThan(0.5);
    expect(camera.x).toBeCloseTo(0.5, 5);
  });
});

describe("panTo", () => {
  it("moves a node to the target point without zooming", () => {
    const view = stage(390, 844, GRID);
    const camera = { x: 0.5, y: 0.5, ratio: 0.7, angle: 0 };
    const node = { x: 0.3, y: 0.15 };
    // The visible area above a 320px drawer: its centre
    const target = { x: 195, y: (844 - 320) / 2 };
    const next = panTo(view, camera, node, target);
    expect(next.ratio).toBe(0.7);
    const at = view.framedToViewport(node, next);
    expect(at.x).toBeCloseTo(target.x, 6);
    expect(at.y).toBeCloseTo(target.y, 6);
  });
});

describe("revealTarget", () => {
  // An 800 by 600 stage with the legend bottom-left and the zoom controls bottom-right
  const legend = { left: 12, top: 480, right: 172, bottom: 588 };
  const zoom = { left: 756, top: 480, right: 788, bottom: 588 };

  it("is null for a node in full view, clear of the overlays", () => {
    expect(revealTarget({ x: 400, y: 300 }, 5, 800, 600, [legend, zoom])).toBeNull();
  });

  it("moves an off-screen node only as far as the margin", () => {
    expect(revealTarget({ x: 1200, y: 300 }, 5, 800, 600, [], 24)).toEqual({ x: 771, y: 300 });
    expect(revealTarget({ x: 400, y: -90 }, 5, 800, 600, [], 24)).toEqual({ x: 400, y: 29 });
  });

  it("a node under an overlay, or whose nearest spot in view is under one, goes to the middle", () => {
    expect(revealTarget({ x: 90, y: 530 }, 5, 800, 600, [legend])).toEqual({ x: 400, y: 300 });
    expect(revealTarget({ x: 90, y: 900 }, 5, 800, 600, [legend])).toEqual({ x: 400, y: 300 });
  });

  it("when the middle is under an overlay too, the node goes to the nearest spot clear of every overlay", () => {
    // A phone stage whose legend runs across the whole middle
    const band = { left: 0, top: 100, right: 390, bottom: 200 };
    const spot = revealTarget({ x: 100, y: 150 }, 5, 390, 300, [band]);
    expect(spot).toEqual({ x: 100, y: 87 });
    expect(revealTarget(spot!, 5, 390, 300, [band])).toBeNull();
  });

  it("a node fully inside the stage stays, however near the edge; one cut by the edge moves in to the margin", () => {
    expect(revealTarget({ x: 400, y: 6 }, 5, 800, 600, [], 24)).toBeNull();
    expect(revealTarget({ x: 794, y: 300 }, 5, 800, 600, [], 24)).toBeNull();
    expect(revealTarget({ x: 400, y: 4 }, 5, 800, 600, [], 24)).toEqual({ x: 400, y: 29 });
  });
});

describe("fitBox", () => {
  // A 620 by 400 viewBox at Sigma's fit on an 1100 by 620 stage: the height limits it, 30px of padding on top and foot
  const BOX: Rect = { left: 116, top: 30, right: 984, bottom: 590 };
  const LEGEND: Rect = { left: 12, top: 500, right: 172, bottom: 608 };
  const TOOLS: Rect = { left: 940, top: 12, right: 1088, bottom: 48 };
  /** The box's rect on screen under a camera. */
  const shown = (view: FitView, camera: typeof DEFAULT_CAMERA): Rect => {
    const at = (x: number, y: number) => view.framedToViewport(view.viewportToFramed({ x, y }, DEFAULT_CAMERA), camera);
    const a = at(BOX.left, BOX.top);
    const b = at(BOX.right, BOX.bottom);
    return { left: a.x, top: a.y, right: b.x, bottom: b.y };
  };

  it("frames the box as before with no floats, or with floats clear of it", () => {
    const view = stage(1100, 620, []);
    expect(fitBox(view, BOX, [])).toEqual(DEFAULT_CAMERA);
    expect(fitBox(view, { ...BOX, left: 200 }, [legendAt(LEGEND)])).toEqual(DEFAULT_CAMERA);
  });

  for (const [name, floats] of [
    ["the legend", [legendAt(LEGEND)]],
    ["the legend and the tools", [legendAt(LEGEND), toolsAt(TOOLS)]],
  ] as const) {
    it(`shrinks the whole box, its aspect kept, clear of ${name} and inside the stage`, () => {
      const view = stage(1100, 620, []);
      const camera = fitBox(view, BOX, [...floats]);
      const b = shown(view, camera);
      // Moved, and never zoomed in past Sigma's frame: beside the legend alone it fits at full size
      expect(camera).not.toEqual(DEFAULT_CAMERA);
      expect(camera.ratio).toBeGreaterThanOrEqual(1);
      for (const f of floats) expect(clearOf(b, f)).toBe(true);
      expect((b.right - b.left) / (b.bottom - b.top)).toBeCloseTo((BOX.right - BOX.left) / (BOX.bottom - BOX.top), 6);
      expect(b.left).toBeGreaterThanOrEqual(0);
      expect(b.top).toBeGreaterThanOrEqual(0);
      expect(b.right).toBeLessThanOrEqual(1100);
      expect(b.bottom).toBeLessThanOrEqual(620);
    });
  }

  it("shrinks the whole box above a drawer that covers its foot, with no float over it", () => {
    const view = { ...stage(1100, 620, []), cover: 200 };
    const camera = fitBox(view, BOX, []);
    const b = shown(view, camera);
    expect(camera.ratio).toBeGreaterThan(1);
    expect(b.bottom).toBeLessThanOrEqual(420);
    expect(b.top).toBeGreaterThanOrEqual(0);
    expect((b.right - b.left) / (b.bottom - b.top)).toBeCloseTo((BOX.right - BOX.left) / (BOX.bottom - BOX.top), 6);
  });

  it("frames the box as before above a drawer clear of it", () => {
    expect(fitBox({ ...stage(1100, 620, []), cover: 20 }, BOX, [])).toEqual(DEFAULT_CAMERA);
  });

  it("is exactly Sigma's frame while every caption fits inside the stage", () => {
    expect(fitBox(stage(1100, 620, []), BOX, [], [{ x: 560, y: 200, r: 6, width: 60 }], 1.4)).toEqual(DEFAULT_CAMERA);
  });
});

describe("viewBoxFrame", () => {
  const BOX = { width: 620, height: 400 };
  const PHONE = { width: 390, height: 760 };
  const unit = 390 / 620;
  const right = (f: { scale: number; left: number }, c: { x: number; r: number; width: number }) =>
    f.left + f.scale * (c.x + c.r) + 4 * Math.max(1, f.scale) + c.width;

  it("is the box as an SVG draws it while nothing is in its way", () => {
    expect(viewBoxFrame(PHONE, BOX)).toEqual({ scale: unit, left: 0, top: (760 - 400 * unit) / 2 });
  });

  it("shrinks the box, never grows it, until a caption at its right edge ends inside the stage", () => {
    const bea = { x: 550, y: 12, r: 6, width: 56 };
    expect(right({ scale: unit, left: 0 }, bea)).toBeGreaterThan(390);
    const frame = viewBoxFrame(PHONE, BOX, [], [bea]);
    expect(frame.scale).toBeLessThan(unit);
    expect(frame.scale).toBeGreaterThan(0.85 * unit);
    expect(frame.left).toBeGreaterThanOrEqual(0);
    expect(right(frame, bea)).toBeLessThanOrEqual(390);
  });

  it("gives up a caption too wide for the stage rather than shrink the drawing to it", () => {
    const wide = { x: 550, y: 12, r: 6, width: 300 };
    expect(viewBoxFrame(PHONE, BOX, [], [wide])).toEqual(viewBoxFrame(PHONE, BOX));
  });

  it("counts from the box's own corner", () => {
    const at = { x: 100, y: 50, ...BOX };
    const bea = { x: 650, y: 62, r: 6, width: 56 };
    expect(viewBoxFrame(PHONE, at, [], [bea])).toEqual(viewBoxFrame(PHONE, BOX, [], [{ ...bea, x: 550, y: 12 }]));
  });

  it("is where the view's camera puts the box", () => {
    const view = stage(390, 760, []);
    const legend = legendAt({ left: 12, top: 480, right: 162, bottom: 748 });
    const captions = [{ x: 550, y: 12, r: 6, width: 56 }];
    const whole = viewBoxFrame(PHONE, BOX);
    const box = { left: 0, top: whole.top, right: 390, bottom: whole.top + 400 * unit };
    const camera = fitBox(view, box, [legend], captions, unit);
    const corner = view.framedToViewport(view.viewportToFramed({ x: box.left, y: box.top }, DEFAULT_CAMERA), camera);
    const frame = viewBoxFrame(PHONE, BOX, [legend], captions);
    expect(frame.left).toBeCloseTo(corner.x, 6);
    expect(frame.top).toBeCloseTo(corner.y, 6);
    expect(frame.scale).toBeCloseTo(unit / camera.ratio, 6);
  });
});

describe("frameCamera", () => {
  it("frames one node at FRAME_MAX_ZOOM, in the middle of the stage", () => {
    const view = stage(800, 600, [[0.3, 0.7]]);
    const camera = frameCamera(view, []);
    expect(camera.ratio).toBeCloseTo(1 / FRAME_MAX_ZOOM, 9);
    const p = view.framedToViewport(view.nodes[0], camera);
    expect(p.x).toBeCloseTo(400, 6);
    expect(p.y).toBeCloseTo(300, 6);
  });

  it("zooms in on a cluster, every node inside the stage and clear of the legend", () => {
    const view = stage(800, 600, [
      [0.3, 0.3],
      [0.6, 0.35],
      [0.45, 0.55],
    ]);
    const legend = legendAt({ left: 12, top: 480, right: 162, bottom: 588 });
    const camera = frameCamera(view, [legend]);
    expect(camera.ratio).toBeLessThan(1);
    expect(camera.ratio).toBeGreaterThan(1 / FRAME_MAX_ZOOM);
    for (const b of boxes(view, camera)) {
      expect(b.left >= 0 && b.top >= 0 && b.right <= 800 && b.bottom <= 600).toBe(true);
      expect(clearOf(b, legend)).toBe(true);
    }
  });

  it("zooms out for nodes past Sigma's fit", () => {
    const view = stage(800, 600, [
      [0, 0],
      [1, 1],
    ]);
    const camera = frameCamera(view, []);
    expect(camera.ratio).toBeGreaterThan(1);
    for (const b of boxes(view, camera)) expect(b.left >= 0 && b.top >= 0 && b.right <= 800 && b.bottom <= 600).toBe(true);
  });

  it("is Sigma's own fit with no nodes or no stage", () => {
    expect(frameCamera(stage(800, 600, []), [])).toEqual(DEFAULT_CAMERA);
    expect(frameCamera(stage(0, 600, [[0.5, 0.5]]), [])).toEqual(DEFAULT_CAMERA);
  });
});
