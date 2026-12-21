import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import type { MultiDirectedGraph } from "graphology";
import { useEffect } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, categoryOf, GraphView, GraphView3D, ThemeProvider, useCategories, type CategoryOf, type GraphData } from "../../src/index.js";
import type { Scene3D } from "../../src/graph3d/scene3d.js";

// jsdom has no WebGL: the 2D renderer and the 3D scene are stand-ins that keep what they were given
const seen = vi.hoisted(() => ({ graph: null as MultiDirectedGraph | null, scene: [] as { id: string; color: string }[] }));
vi.mock("../../src/graph/renderer.js", () => ({
  createRenderer: (graph: MultiDirectedGraph) => {
    seen.graph = graph;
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
      framedGraphToViewport: (p: unknown) => p,
      viewportToFramedGraph: (p: unknown) => p,
      viewportToGraph: (p: unknown) => p,
      graphToViewport: (p: unknown) => p,
      getBBox: () => ({ x: [0, 1], y: [0, 1] }),
      getCustomBBox: () => null,
    };
    return {
      sigma,
      select: () => {},
      placeLabels: () => {},
      swap: () => {},
      lost: () => false,
      relabel: () => {},
      frame: () => {},
      natural: () => {},
      captionWidth: () => 0,
      drawSwapped: () => {},
      cursor: () => {},
      reink: () => {},
    };
  },
}));
vi.mock("../../src/graph3d/scene3d.js", async (original) => ({
  ...(await original<typeof import("../../src/graph3d/scene3d.js")>()),
  createScene3D: (...args: unknown[]): Scene3D => {
    seen.scene = args[2] as { id: string; color: string }[];
    const fake = {
      setPositions: vi.fn(),
      positions: vi.fn(() => new Map()),
      paint: vi.fn((nodes: { id: string; color: string }[]) => void (seen.scene = nodes)),
      select: vi.fn(),
      light: vi.fn(),
      cursor: vi.fn(),
      show: vi.fn(),
      fit: vi.fn(),
      orbit: vi.fn(),
      zoom: vi.fn(),
      camera: vi.fn(() => ({ position: [0, 0, 1], target: [0, 0, 0] })),
      moved: vi.fn(() => false),
      fly: vi.fn(),
      flyKey: vi.fn(),
      density: vi.fn(),
      drawing: vi.fn(),
      dispose: vi.fn(),
    };
    return fake as unknown as Scene3D;
  },
}));

afterEach(() => {
  cleanup();
  seen.graph = null;
  seen.scene = [];
});

// A team property puts nodes in categories across labels; Monica has none, so she is uncategorised
const result: GraphData = {
  edges: [{ id: "e", type: "WORKS_AT", source: "richard", target: "pied-piper", properties: {} }],
  nodes: [
    { id: "richard", labels: ["Person"], properties: { name: "Richard", team: "Pied Piper" } },
    { id: "pied-piper", labels: ["Company"], properties: { name: "Pied Piper", team: "Pied Piper" } },
    { id: "gavin", labels: ["Person"], properties: { name: "Gavin", team: "Hooli" } },
    { id: "monica", labels: ["Person"], properties: { name: "Monica" } },
  ],
};

const byTeam: CategoryOf = (n) => (typeof n.properties.team === "string" ? n.properties.team : null);

type Api = ReturnType<typeof useCategories>;
const box: { api?: Api } = {};
function Probe() {
  const api = useCategories();
  useEffect(() => void (box.api = api));
  return null;
}

function ui(of?: CategoryOf) {
  return (
    <ThemeProvider>
      <CategoryProvider categoryOf={of}>
        <Probe />
        <GraphView nodes={result.nodes} edges={result.edges} layout="circular" />
        <GraphView3D nodes={result.nodes} edges={result.edges} />
      </CategoryProvider>
    </ThemeProvider>
  );
}

async function shown(of?: CategoryOf) {
  const view = render(ui(of));
  await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
  await waitFor(() => expect(seen.scene).toHaveLength(4));
  return view;
}

/** The colour each legend entry's swatch draws, by its name. */
function legend(): Record<string, string | null> {
  const out: Record<string, string | null> = {};
  for (const item of within(screen.getByRole("list", { name: "Legend" })).getAllByRole("listitem")) {
    const name = item.querySelector(".gu-legend-name")?.textContent ?? item.textContent!;
    out[name.trim()] = item.querySelector(".gu-legend-swatch")!.getAttribute("data-colour");
  }
  return out;
}

const colour2d = (id: string) => seen.graph!.getNodeAttribute(id, "color") as string;
const colour3d = (id: string) => seen.scene.find((n) => n.id === id)!.color;

describe("CategoryProvider categoryOf", () => {
  it("defaults to the first label", async () => {
    await shown();
    expect(box.api!.categoryOf).toBe(categoryOf);
    expect(seen.graph!.getNodeAttribute("richard", "category")).toBe("Person");
    expect(box.api!.registry.slot("Person")).toBe(0);
    expect(box.api!.propertyKeys("Person")).toEqual(["name", "team"]);
  });

  it("a property categoryOf gives each node the same slot in 2D, 3D and the legend", async () => {
    await shown(byTeam);
    const { registry, propertyKeys } = box.api!;
    expect(registry.slot("Pied Piper")).toBe(0);
    expect(registry.slot("Hooli")).toBe(1);
    expect(registry.slot("Person")).toBeNull();
    // The style popover offers the keys of the category's nodes, across their labels
    expect(propertyKeys("Hooli")).toEqual(["name", "team"]);
    const colours = legend();
    expect(Object.keys(colours)).toEqual(["Pied Piper", "Hooli", "Other"]);
    for (const [id, team] of [
      ["richard", "Pied Piper"],
      ["pied-piper", "Pied Piper"],
      ["gavin", "Hooli"],
      ["monica", "Other"],
    ]) {
      expect(colour2d(id), id).toBe(colours[team]);
      expect(colour3d(id), id).toBe(colours[team]);
    }
    expect(colours["Pied Piper"]).not.toBe(colours.Hooli);
  });

  it("null is uncategorised: the node draws in Other, as one with no label does", async () => {
    await shown(byTeam);
    expect(seen.graph!.getNodeAttribute("monica", "category")).toBeNull();
    expect(colour2d("monica")).toBe(legend().Other);
  });

  it("a new categoryOf categorises the graph on screen again, without a new layout", async () => {
    const view = await shown();
    const graph = seen.graph!;
    const at = graph.getNodeAttributes("gavin");
    view.rerender(ui(byTeam));
    await waitFor(() => expect(Object.keys(legend())).toEqual(["Pied Piper", "Hooli", "Other"]));
    expect(seen.graph).toBe(graph);
    expect(graph.getNodeAttribute("gavin", "category")).toBe("Hooli");
    expect(colour2d("gavin")).toBe(legend().Hooli);
    await waitFor(() => expect(colour3d("gavin")).toBe(legend().Hooli));
    expect({ x: graph.getNodeAttribute("gavin", "x"), y: graph.getNodeAttribute("gavin", "y") }).toEqual({ x: at.x, y: at.y });
    await act(async () => {});
  });
});
