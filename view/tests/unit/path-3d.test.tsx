import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CategoryProvider,
  GraphStage,
  GraphView,
  GraphView3D,
  ThemeProvider,
  VIEW_NOTES,
  type GraphData,
  type GraphView3DProps,
  type GraphViewProps,
} from "../../src/index.js";
import type { Emphasis } from "../../src/graph/renderer.js";
import type { Scene3D } from "../../src/graph3d/scene3d.js";
import type { Point3 } from "../../src/graph3d/space.js";

// The path in 3D: one search for both views, so a selection lights the same nodes and relationships in each. jsdom has
// no WebGL: the 2D renderer and the 3D scene stand in, each recording what it was told to light
const fake = vi.hoisted(() => ({
  selects: [] as { id: string | null; emphasis?: Emphasis }[],
  scene: null as null | Record<string, ReturnType<typeof vi.fn>>,
  options: null as null | { onPick(id: string | null, event?: Partial<PointerEvent>): void; badges?: () => HTMLElement | null },
}));

vi.mock("../../src/graph/renderer.js", () => ({
  createRenderer: () => {
    const camera = {
      on: () => {},
      removeListener: () => {},
      getState: () => ({ x: 0.5, y: 0.5, ratio: 1, angle: 0 }),
      setState: () => {},
      animate: async () => {},
    };
    const sigma = {
      on: () => {},
      removeListener: () => {},
      kill: () => {},
      resize: () => {},
      refresh: () => {},
      getSetting: () => false,
      setSetting: () => {},
      getCamera: () => camera,
      getNodeDisplayData: () => ({ x: 0.5, y: 0.5, size: 4 }),
      getNodeState: () => ({ isHidden: false }),
      framedGraphToViewport: (p: { x: number; y: number }) => p,
      scaleSize: (size: number) => size,
      viewportToFramedGraph: (p: { x: number; y: number }) => p,
      viewportToGraph: (p: { x: number; y: number }) => p,
      graphToViewport: (p: { x: number; y: number }) => p,
      getBBox: () => ({ x: [0, 1], y: [0, 1] }),
      getCustomBBox: () => null,
      setCustomBBox: () => {},
    };
    return {
      sigma,
      select: (id: string | null, emphasis?: Emphasis) => fake.selects.push({ id, emphasis }),
      placeLabels: () => {},
      swap: () => void (fake.selects = []),
      lost: () => false,
      relabel: () => {},
      frame: () => {},
      natural: () => {},
      captionWidth: () => 0,
      drawSwapped: () => {},
      reink: () => {},
      cursor: () => {},
    };
  },
}));

vi.mock("../../src/graph3d/scene3d.js", async (original) => {
  const real = await original<typeof import("../../src/graph3d/scene3d.js")>();
  return {
    ...real,
    createScene3D: (...args: unknown[]): Scene3D => {
      fake.options = args[4] as typeof fake.options;
      const placed = new Map();
      const scene = {
        setPositions: vi.fn((p: Map<string, unknown>) => p.forEach((v, k) => placed.set(k, v))),
        positions: vi.fn(() => new Map(placed)),
        paint: vi.fn(),
        select: vi.fn(),
        light: vi.fn(),
        show: vi.fn(),
        fit: vi.fn(),
        orbit: vi.fn(),
        zoom: vi.fn(),
        camera: vi.fn(() => ({ position: [0, 0, 1], target: [0, 0, 0] })),
        moved: vi.fn(() => false),
        fly: vi.fn(),
        flyKey: vi.fn(),
        density: vi.fn(),
        cursor: vi.fn(),
        reveal: vi.fn(),
        screen: vi.fn(() => new Map()),
        drawing: vi.fn(),
        dispose: vi.fn(),
      };
      fake.scene = scene;
      return scene as unknown as Scene3D;
    },
  };
});

beforeEach(() => {
  fake.selects = [];
  fake.scene = null;
  fake.options = null;
});
afterEach(cleanup);

// a to c: one hop back along c -> a either way round, two (a -> b -> c) following the arrows; c to d: one hop
// either way round (d -> c), none following them
const graph: GraphData = {
  nodes: ["a", "b", "c", "d"].map((id) => ({ id, labels: ["Person"], properties: { name: id.toUpperCase() } })),
  edges: [
    { id: "e1", type: "KNOWS", source: "a", target: "b", properties: {} },
    { id: "e2", type: "KNOWS", source: "b", target: "c", properties: {} },
    { id: "e3", type: "KNOWS", source: "c", target: "a", properties: {} },
    { id: "e4", type: "KNOWS", source: "d", target: "c", properties: {} },
  ],
};
const EDGE_IDS = graph.edges.map((e) => e.id);
const positions = new Map<string, Point3>(graph.nodes.map((n, i) => [n.id, [i, 0, 0]]));

function in2d(props: Partial<GraphViewProps>) {
  return render(
    <ThemeProvider>
      <CategoryProvider>
        <GraphView nodes={graph.nodes} edges={graph.edges} layout="circular" {...props} />
      </CategoryProvider>
    </ThemeProvider>,
  );
}

async function in3d(props: Partial<GraphView3DProps>) {
  const view = render(
    <ThemeProvider>
      <CategoryProvider>
        <GraphView3D nodes={graph.nodes} edges={graph.edges} positions={positions} {...props} />
      </CategoryProvider>
    </ThemeProvider>,
  );
  await waitFor(() => expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "done"));
  return view;
}

/** What 2D lit last: the match it handed the renderer, as sorted ids. */
function lit2d() {
  const match = fake.selects.at(-1)?.emphasis?.match;
  return match ? { nodes: [...match.nodes].sort(), edges: [...match.edges].sort() } : null;
}

/** What 3D lit last: the match it handed the scene, its relationships by id. */
function lit3d() {
  const match = fake.scene!.light.mock.calls.at(-1)?.[0] as { nodes: string[]; edges: number[] } | null;
  return match ? { nodes: [...match.nodes].sort(), edges: match.edges.map((j) => EDGE_IDS[j]).sort() } : null;
}

describe("the path in 2D and 3D", () => {
  for (const [directed, picked, nodes, edges] of [
    [false, ["a", "c"], ["a", "c"], ["e3"]],
    [true, ["a", "c"], ["a", "b", "c"], ["e1", "e2"]],
    [false, ["a", "c", "d"], ["a", "c", "d"], ["e3", "e4"]],
    [true, ["a", "c", "d"], ["a", "b", "c"], ["e1", "e2"]],
  ] as const) {
    it(`lights the same nodes and relationships for ${picked.join(", ")}, ${directed ? "directed" : "either way round"}`, async () => {
      const selection = { selectedIds: picked.slice(0, -1), selectedId: picked.at(-1)!, directed, onSelectMany: () => {} };
      const flat = in2d(selection);
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(lit2d()).toEqual({ nodes, edges }));
      flat.unmount();
      await in3d(selection);
      expect(lit3d()).toEqual({ nodes, edges });
      // Every selected node in a halo
      expect(fake.scene!.select).toHaveBeenLastCalledWith(picked);
    });
  }
});

describe("GraphView3D's path", () => {
  it("badges each picked node, says the hops with the path's nodes, and lights none for one node", async () => {
    const view = await in3d({ selectedIds: ["a"], selectedId: "c", directed: true });
    const badges = [...document.querySelectorAll<HTMLElement>(".gu-graph-badge")];
    expect(badges.map((b) => [b.dataset.node, b.textContent])).toEqual([
      ["a", VIEW_NOTES.pathStart],
      ["c", VIEW_NOTES.pathBadge(2)],
    ]);
    // The scene places them over their nodes on each frame
    expect(fake.options!.badges!()).toBe(badges[0].parentElement);
    const note = document.querySelector(".gu-graph-note")!;
    expect(note).toHaveTextContent(VIEW_NOTES.pathHops(2, "A", "C"));
    expect(note.querySelector(".gu-sr-only")).toHaveTextContent(VIEW_NOTES.pathNodes(["A", "B", "C"]));
    view.rerender(
      <ThemeProvider>
        <CategoryProvider>
          <GraphView3D nodes={graph.nodes} edges={graph.edges} positions={positions} selectedIds={[]} selectedId="c" />
        </CategoryProvider>
      </ThemeProvider>,
    );
    expect(document.querySelector(".gu-graph-badge")).toBeNull();
    expect(fake.scene!.light).toHaveBeenLastCalledWith(null);
  });

  it("P and Shift+P walk the path by keyboard, and the stage's description says so", async () => {
    await in3d({ selectedIds: ["a"], selectedId: "c", directed: true });
    const region = screen.getByRole("region", { name: "3D graph" });
    act(() => region.focus());
    const says = () => screen.getByRole("status", { name: "Graph cursor" }).textContent;
    const press = (key: string, shiftKey = false) => fireEvent.keyDown(region, { key, shiftKey });
    expect(region).toHaveAccessibleDescription(/P and Shift\+P step along the path between the selected nodes/);
    press("p");
    expect(says()).toBe("A, Person, 1 of 4");
    press("p");
    expect(says()).toBe("B, Person, 2 of 4");
    press("P", true);
    expect(says()).toBe("A, Person, 1 of 4");
    // Back past the start: the path's end
    press("P", true);
    expect(says()).toBe("C, Person, 3 of 4");
    expect(fake.scene!.reveal).toHaveBeenLastCalledWith("c", expect.any(Boolean));
  });

  it("Shift+click, Ctrl+click and Shift+Enter add a node to the selection; a plain click and a touch select one", async () => {
    const onSelect = vi.fn();
    const onSelectMany = vi.fn();
    await in3d({ selectedId: "a", onSelect, onSelectMany });
    const pick = (id: string, keys: Partial<PointerEvent>) =>
      act(() => fake.options!.onPick(id, { pointerType: "mouse", shiftKey: false, ctrlKey: false, metaKey: false, ...keys }));
    pick("c", { shiftKey: true });
    expect(onSelectMany).toHaveBeenLastCalledWith(["a", "c"], "click", ["e3"]);
    expect(onSelect).toHaveBeenLastCalledWith(null);
    pick("b", { ctrlKey: true, metaKey: true });
    expect(onSelectMany).toHaveBeenLastCalledWith(["a", "c", "b"], "click", ["e1", "e2", "e3"]);
    pick("d", { pointerType: "touch", shiftKey: true });
    expect(onSelect).toHaveBeenLastCalledWith("d");
    const region = screen.getByRole("region", { name: "3D graph" });
    act(() => region.focus());
    expect(region).toHaveAccessibleDescription(/Shift\+Enter adds the node to the selection or takes it out/);
    // The app keeps "a" selected: the touch's pick cleared the nodes added, so Shift+Enter on d adds it to "a" alone
    fireEvent.keyDown(region, { key: "End" });
    fireEvent.keyDown(region, { key: "Enter", shiftKey: true });
    expect(onSelectMany).toHaveBeenLastCalledWith(["a", "d"], "click", []);
  });

  it("asks the database through onFindPath, as in 2D, and says what it found", async () => {
    const onFindPath = vi.fn(async () => ({ legs: [null] }));
    await in3d({ selectedIds: ["c"], selectedId: "d", directed: true, onFindPath });
    expect(document.querySelector(".gu-graph-note")).toHaveTextContent(VIEW_NOTES.pathNotLoaded("C", "D"));
    fireEvent.click(screen.getByRole("button", { name: VIEW_NOTES.pathFind }));
    expect(onFindPath).toHaveBeenCalledWith(expect.objectContaining({ ids: ["c", "d"], directed: true }));
    await waitFor(() => expect(document.querySelector(".gu-graph-note")).toHaveTextContent(VIEW_NOTES.pathNotConnected("C", "D")));
    expect(screen.queryByRole("button", { name: VIEW_NOTES.pathFind })).toBeNull();
  });
});

describe("GraphStage's path in 3D", () => {
  it("draws it there, with no note sending it to 2D, and passes directed and onFindPath on", async () => {
    const onFindPath = vi.fn(async () => ({ legs: [] }));
    render(
      <ThemeProvider>
        <CategoryProvider>
          <GraphStage
            nodes={graph.nodes}
            edges={graph.edges}
            dimension="3d"
            directed
            onFindPath={onFindPath}
            view3d={{ positions, selectedIds: ["a"], selectedId: "c", onSelectMany: () => {} }}
          />
        </CategoryProvider>
      </ThemeProvider>,
    );
    await waitFor(() => expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "done"));
    expect(document.querySelector(".gu-graph-note")).not.toHaveTextContent(VIEW_NOTES.pathIn3d);
    expect(document.querySelector(".gu-graph-note")).toHaveTextContent(VIEW_NOTES.pathHops(2, "A", "C"));
    expect(screen.getByRole("button", { name: VIEW_NOTES.pathFind })).toBeInTheDocument();
  });
});
