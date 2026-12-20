import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CategoryProvider,
  GraphView3D,
  locationOf,
  ThemeProvider,
  VIEW_NOTES,
  type GraphData,
  type GraphView3DApi,
  type GraphView3DProps,
} from "../../src/index.js";
import { FLY_HELP } from "../../src/graph3d/GraphView3D.js";
import type { Scene3D } from "../../src/graph3d/scene3d.js";
import { citiesGraph, peopleInCities } from "../fixtures/cities.js";

// jsdom has no WebGL: a scene that records its calls stands in for three.js; the layout code stays real
const scene = vi.hoisted(() => ({
  current: null as null | Record<string, ReturnType<typeof vi.fn>>,
  nodes: [] as { id: string; label: string; size: number }[],
  edges: [] as [string, string][],
  // The options of each layout the view started, newest last
  layouts: [] as { preset?: string }[],
}));
vi.mock("../../src/graph3d/scene3d.js", async (original) => {
  const real = await original<typeof import("../../src/graph3d/scene3d.js")>();
  return {
    ...real,
    startLayout3d: (...args: Parameters<typeof real.startLayout3d>) => {
      scene.layouts.push(args[2]);
      return real.startLayout3d(...args);
    },
    createScene3D: (...args: unknown[]): Scene3D => {
      scene.nodes = args[2] as { id: string; label: string; size: number }[];
      scene.edges = args[3] as [string, string][];
      const placed = new Map();
      const fake = {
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
        // a in the middle, b right of it and c below
        screen: vi.fn(() => new Map(Object.entries({ a: { x: 100, y: 100 }, b: { x: 180, y: 100 }, c: { x: 100, y: 170 } }))),
        drawing: vi.fn(),
        dispose: vi.fn(),
      };
      scene.current = fake;
      return fake as unknown as Scene3D;
    },
  };
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const graph: GraphData = {
  nodes: [
    { id: "a", labels: ["Person"], properties: { name: "Richard" } },
    { id: "b", labels: ["Company"], properties: { name: "Pied Piper" } },
    { id: "c", labels: ["Person"], properties: { name: "Dinesh" } },
  ],
  edges: [{ id: "e", type: "WORKS_AT", source: "a", target: "b", properties: {} }],
};

function view(onReady?: (api: GraphView3DApi) => void, more: Partial<GraphView3DProps> = {}) {
  return render(
    <ThemeProvider>
      <CategoryProvider>
        <GraphView3D nodes={graph.nodes} edges={graph.edges} onReady={onReady} {...more} />
      </CategoryProvider>
    </ThemeProvider>,
  );
}

describe("GraphView3D sizes", () => {
  it("draws a diamond's sphere at its style's size, as a circle's: the 2D view's larger drawn size is not the sphere's", async () => {
    render(
      <ThemeProvider>
        <CategoryProvider initialStyles={{ Person: { size: 7, shape: "diamond" }, Company: { size: 7 } }}>
          <GraphView3D nodes={graph.nodes} edges={graph.edges} />
        </CategoryProvider>
      </ThemeProvider>,
    );
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    expect(scene.nodes.find((n) => n.id === "a")!.size).toBeCloseTo(7, 9);
    expect(scene.nodes.find((n) => n.id === "b")!.size).toBe(7);
    await act(async () => {});
  });
});

describe("GraphView3D tools", () => {
  it("with the callbacks, Edges and Labels switches in the tools say the state and call back", async () => {
    const onShowEdgesChange = vi.fn();
    const onShowLabelsChange = vi.fn();
    render(
      <ThemeProvider>
        <CategoryProvider>
          <GraphView3D
            nodes={graph.nodes}
            edges={graph.edges}
            showEdges
            showLabels={false}
            onShowEdgesChange={onShowEdgesChange}
            onShowLabelsChange={onShowLabelsChange}
            tools={<button type="button">Find</button>}
            note="3 nodes have no vector."
          />
        </CategoryProvider>
      </ThemeProvider>,
    );
    const edges = await screen.findByRole("button", { name: "Edges" });
    const labels = screen.getByRole("button", { name: "Labels" });
    expect(edges).toHaveAttribute("aria-pressed", "true");
    expect(labels).toHaveAttribute("aria-pressed", "false");
    expect(edges.closest(".gu-graph-tools")).toBe(screen.getByRole("button", { name: "Find" }).closest(".gu-graph-tools"));
    // First in the Tab order, before the stage
    expect(edges.compareDocumentPosition(screen.getByRole("region", { name: "3D graph" })) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    fireEvent.click(edges);
    fireEvent.click(labels);
    expect(onShowEdgesChange.mock.calls[0][0]).toBe(false);
    expect(onShowLabelsChange.mock.calls[0][0]).toBe(true);
    expect(document.querySelector(".gu-graph-note")).toHaveTextContent("3 nodes have no vector.");
    await act(async () => {});
  });

  for (const empty of [false, ""] as const) {
    it(`tools={${JSON.stringify(empty)}} and note={${JSON.stringify(empty)}} draw no float`, async () => {
      render(
        <ThemeProvider>
          <CategoryProvider>
            <GraphView3D nodes={graph.nodes} edges={graph.edges} tools={empty} note={empty} />
          </CategoryProvider>
        </ThemeProvider>,
      );
      await vi.waitFor(() => expect(scene.current).not.toBeNull());
      expect(document.querySelector(".gu-graph-tools")).toBeNull();
      expect(document.querySelector(".gu-graph3d p.gu-float")).toBeNull();
      await act(async () => {});
    });
  }

  it("without the callbacks or tools, there is no tools float", async () => {
    view();
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    expect(document.querySelector(".gu-graph-tools")).toBeNull();
    await act(async () => {});
  });
});

describe("GraphView3D with a scene", () => {
  it("0 fits, but Ctrl, Cmd or Alt with a key is left to the browser (page zoom)", async () => {
    view();
    const region = await screen.findByRole("region", { name: "3D graph" });
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    const fit = scene.current!.fit;
    fit.mockClear();
    for (const modifier of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) {
      for (const key of ["0", "-", "=", "ArrowLeft"]) {
        expect(fireEvent.keyDown(region, { key, ...modifier })).toBe(true);
      }
    }
    expect(fit).not.toHaveBeenCalled();
    expect(scene.current!.zoom).not.toHaveBeenCalled();
    expect(scene.current!.orbit).not.toHaveBeenCalled();
    expect(fireEvent.keyDown(region, { key: "0" })).toBe(false);
    expect(fit).toHaveBeenCalledOnce();
  });

  it("positions given while the scene is still loading are the ones it starts with", async () => {
    const tree = (positions?: Map<string, [number, number, number]>) => (
      <ThemeProvider>
        <CategoryProvider>
          <GraphView3D nodes={graph.nodes} edges={graph.edges} positions={positions} />
        </CategoryProvider>
      </ThemeProvider>
    );
    const { rerender, container } = render(tree());
    const given = new Map<string, [number, number, number]>([
      ["a", [1, 2, 3]],
      ["b", [4, 5, 6]],
      ["c", [7, 8, 9]],
    ]);
    rerender(tree(given));
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    await vi.waitFor(() => expect(container.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "done"));
    expect(scene.current!.setPositions).toHaveBeenCalledWith(given);
  });

  it("a layout worker that fails lays out on the main thread once and reaches done", async () => {
    const made: StubWorker[] = [];
    // kosmeo's worker: its code does not load, so its "error" event fires once the request is sent
    class StubWorker {
      onmessage: ((event: MessageEvent) => void) | null = null;
      terminated = false;
      failed?: () => void;
      constructor() {
        made.push(this);
      }
      postMessage() {
        queueMicrotask(() => this.failed?.());
      }
      terminate() {
        this.terminated = true;
      }
      addEventListener(type: string, listener: () => void) {
        if (type === "error") this.failed = listener;
      }
      removeEventListener() {}
    }
    vi.stubGlobal("Worker", StubWorker);
    const onReady = vi.fn();
    view(onReady);
    await vi.waitFor(() => expect(screen.getByRole("region", { name: "3D graph" }).parentElement).toHaveAttribute("data-layout", "done"));
    expect(made).toHaveLength(1);
    expect(made[0].terminated).toBe(true);
    expect(onReady).toHaveBeenCalledOnce();
    const positions = [...(onReady.mock.calls[0][0] as GraphView3DApi).positions().values()];
    expect(positions).toHaveLength(3);
    expect(positions.some(([x, y, z]) => Math.hypot(x, y, z) > 0)).toBe(true);
    expect(new Set(positions.map((p) => p.join(","))).size).toBe(3);
    await act(async () => {});
  });
  it("a layout worker the page refuses to build lays out on the main thread and reaches done", async () => {
    vi.stubGlobal(
      "Worker",
      class {
        constructor() {
          throw new DOMException("Refused to create a worker", "SecurityError");
        }
      },
    );
    const onReady = vi.fn();
    view(onReady);
    await vi.waitFor(() => expect(screen.getByRole("region", { name: "3D graph" }).parentElement).toHaveAttribute("data-layout", "done"));
    expect(onReady).toHaveBeenCalledOnce();
    const positions = [...(onReady.mock.calls[0][0] as GraphView3DApi).positions().values()];
    expect(positions).toHaveLength(3);
    expect(new Set(positions.map((p) => p.join(","))).size).toBe(3);
    await act(async () => {});
  });
});

describe("GraphView3D's keyboard cursor", () => {
  async function focused(more: Partial<GraphView3DProps> = {}) {
    scene.current = null;
    const result = view(undefined, more);
    await vi.waitFor(() => expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "done"));
    const region = screen.getByRole("region", { name: "3D graph" });
    act(() => region.focus());
    const says = () => screen.getByRole("status", { name: "Graph cursor" }).textContent;
    return { ...result, region, says, press: (key: string, shiftKey = false) => fireEvent.keyDown(region, { key, shiftKey }) };
  }

  it("the arrows step to the nearest node that way, Home and End to the first and last, each said and kept in view", async () => {
    const { press, says } = await focused();
    expect(says()).toBe("");
    // The first arrow starts on the first node
    expect(press("ArrowRight")).toBe(false);
    expect(says()).toBe("Richard, Person, 1 of 3");
    expect(scene.current!.cursor).toHaveBeenLastCalledWith("a");
    press("ArrowRight");
    expect(says()).toBe("Pied Piper, Company, 2 of 3");
    // Nothing further right: it stays
    press("ArrowRight");
    expect(says()).toBe("Pied Piper, Company, 2 of 3");
    press("Home");
    press("ArrowDown");
    expect(says()).toBe("Dinesh, Person, 3 of 3");
    press("Home");
    expect(says()).toBe("Richard, Person, 1 of 3");
    press("End");
    expect(says()).toBe("Dinesh, Person, 3 of 3");
    expect(scene.current!.reveal).toHaveBeenLastCalledWith("c", expect.any(Boolean));
    expect(scene.current!.orbit).not.toHaveBeenCalled();
  });

  it("starts on the selected node, Enter selects, Escape clears the cursor and is then the page's", async () => {
    const onSelect = vi.fn();
    const { press, says } = await focused({ selectedId: "b", onSelect });
    press("ArrowLeft");
    expect(says()).toBe("Pied Piper, Company, 2 of 3");
    press("ArrowLeft");
    press("Enter");
    expect(onSelect).toHaveBeenLastCalledWith("a");
    expect(press("Escape")).toBe(false);
    expect(says()).toBe("");
    expect(scene.current!.cursor).toHaveBeenLastCalledWith(null);
    expect(press("Escape")).toBe(true);
    expect(press("Enter")).toBe(true);
  });

  it("Shift with an arrow turns the view, and the keys are the stage's description", async () => {
    const { press, region } = await focused();
    press("ArrowRight", true);
    expect(scene.current!.orbit).toHaveBeenCalledOnce();
    expect(scene.current!.cursor).not.toHaveBeenCalledWith("a");
    expect(region).toHaveAccessibleDescription(/Arrow keys move between nodes.*Shift with an arrow key turns the view/);
  });

  it("a press on the stage takes focus out of a text field, with no ring or cursor until a key the stage takes; out of a button it leaves focus", async () => {
    const { press, says, region } = await focused();
    press("Home");
    expect(says()).toBe("Richard, Person, 1 of 3");
    const field = document.body.appendChild(document.createElement("textarea"));
    const button = document.body.appendChild(document.createElement("button"));
    try {
      act(() => field.focus());
      expect(says()).toBe("");
      fireEvent.pointerDown(region);
      expect(region).toHaveFocus();
      expect(region).toHaveAttribute("data-pointer");
      expect(says()).toBe("");
      expect(scene.current!.cursor).toHaveBeenLastCalledWith(null);
      // A key the stage leaves (an app's own) shows nothing; one it takes brings the ring and the cursor back
      press("s");
      expect(region).toHaveAttribute("data-pointer");
      press("ArrowRight");
      expect(region).not.toHaveAttribute("data-pointer");
      expect(says()).toBe("Pied Piper, Company, 2 of 3");
      // Out of a button the press leaves focus alone
      act(() => button.focus());
      fireEvent.pointerDown(region);
      expect(button).toHaveFocus();
    } finally {
      field.remove();
      button.remove();
    }
  });

  it("is drawn and said only while the stage has focus, and an arrow brings back one turned out of view", async () => {
    const { press, says, region } = await focused();
    press("Home");
    act(() => region.blur());
    expect(says()).toBe("");
    expect(scene.current!.cursor).toHaveBeenLastCalledWith(null);
    act(() => region.focus());
    expect(says()).toBe("Richard, Person, 1 of 3");
    scene.current!.screen.mockReturnValueOnce(new Map([["b", { x: 1, y: 1 }]]));
    scene.current!.reveal.mockClear();
    press("ArrowRight");
    expect(says()).toBe("Richard, Person, 1 of 3");
    expect(scene.current!.reveal).toHaveBeenCalledWith("a", expect.any(Boolean));
  });
});

describe("GraphView3D's meter", () => {
  it("says how the layout ran once it is drawn, and drawing() has the same facts", async () => {
    const onReady = vi.fn();
    view(onReady, { meter: true });
    const line = document.querySelector(".gu-graph-meter")!;
    expect(line).toHaveAttribute("data-waiting");
    await vi.waitFor(() => expect(line).not.toHaveAttribute("data-waiting"));
    expect(line).toHaveTextContent(/^classic · CPU · \d+(\.\d)? m?s$/);
    const { run } = (onReady.mock.calls[0][0] as GraphView3DApi).drawing();
    expect(run).toMatchObject({ preset: "classic", device: "cpu", cut: false });
  });

  it("is not there without the prop, nor with positions, which run no layout", async () => {
    view();
    await vi.waitFor(() => expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "done"));
    expect(document.querySelector(".gu-graph-meter")).toBeNull();
    cleanup();
    view(undefined, { meter: true, positions: new Map([["a", [1, 2, 3]]]) });
    expect(document.querySelector(".gu-graph-meter")).toBeNull();
    await act(async () => {});
  });
});

describe("GraphView3D in a hidden tab", () => {
  it("starts three.js and its layout only once its box has a size", async () => {
    const observers: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(fn: () => void) {
          observers.push(fn);
        }
        observe() {}
        disconnect() {}
      },
    );
    scene.current = null;
    view();
    const region = screen.getByRole("region", { name: "3D graph" });
    await new Promise((done) => setTimeout(done, 20));
    expect(scene.current).toBeNull();
    Object.defineProperty(region, "clientWidth", { value: 300, configurable: true });
    Object.defineProperty(region, "clientHeight", { value: 200, configurable: true });
    act(() => observers.forEach((fn) => fn()));
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
  });
});

describe("GraphView3D fly mode", () => {
  beforeEach(() => localStorage.clear());

  it("a Fly toggle beside Fit, described by its help, switches the scene to fly and back", async () => {
    view();
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    const fly = screen.getByRole("button", { name: "Fly" });
    expect(fly).toHaveAttribute("aria-pressed", "false");
    expect(fly).toHaveAccessibleDescription(FLY_HELP);
    expect(fly.closest(".gu-graph3d-controls")).toBe(screen.getByRole("button", { name: "Fit" }).closest(".gu-graph3d-controls"));
    await vi.waitFor(() => expect(scene.current!.fly).toHaveBeenLastCalledWith(false));
    fireEvent.click(fly);
    expect(fly).toHaveAttribute("aria-pressed", "true");
    expect(scene.current!.fly).toHaveBeenLastCalledWith(true);
    fireEvent.click(fly);
    expect(scene.current!.fly).toHaveBeenLastCalledWith(false);
    await act(async () => {});
  });

  it("opens the help once, on the first switch-on; dismissed, it stays away", async () => {
    view();
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    const fly = screen.getByRole("button", { name: "Fly" });
    fireEvent.click(fly);
    await act(async () => {});
    const help = await screen.findByRole("dialog", { name: FLY_HELP });
    expect(help).toHaveTextContent(FLY_HELP);
    // Takes no focus
    expect(help).not.toContainElement(document.activeElement as HTMLElement);
    fireEvent.keyDown(help, { key: "Escape" });
    await vi.waitFor(() => expect(localStorage.getItem("kosmeo-view-fly-help")).toBe("1"));
    fireEvent.click(fly);
    fireEvent.click(fly);
    await act(async () => {});
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("arrows move instead of orbiting, Shift speeds up, + and - stay inert, 0 fits, and Escape leaves", async () => {
    view();
    const region = await screen.findByRole("region", { name: "3D graph" });
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    localStorage.setItem("kosmeo-view-fly-help", "1");
    fireEvent.click(screen.getByRole("button", { name: "Fly" }));
    const s = scene.current!;
    expect(fireEvent.keyDown(region, { key: "ArrowUp", shiftKey: true })).toBe(false);
    expect(s.flyKey).toHaveBeenCalledWith("forward", true);
    expect(s.flyKey).toHaveBeenCalledWith("fast", true);
    fireEvent.keyUp(region, { key: "ArrowUp" });
    expect(s.flyKey).toHaveBeenLastCalledWith("forward", false);
    for (const [key, name] of [
      ["ArrowDown", "back"],
      ["ArrowLeft", "left"],
      ["ArrowRight", "right"],
    ]) {
      fireEvent.keyDown(region, { key });
      expect(s.flyKey).toHaveBeenLastCalledWith(name, true);
    }
    expect(s.orbit).not.toHaveBeenCalled();
    expect(fireEvent.keyDown(region, { key: "+" })).toBe(true);
    expect(s.zoom).not.toHaveBeenCalled();
    s.fit.mockClear();
    fireEvent.keyDown(region, { key: "0" });
    expect(s.fit).toHaveBeenCalledOnce();
    expect(fireEvent.keyDown(region, { key: "Escape" })).toBe(false);
    expect(screen.getByRole("button", { name: "Fly" })).toHaveAttribute("aria-pressed", "false");
    expect(s.fly).toHaveBeenLastCalledWith(false);
    await act(async () => {});
  });
});

describe("GraphView3D without providers", () => {
  beforeEach(() => {
    localStorage.clear();
    delete document.documentElement.dataset.theme;
  });

  it("draws nodes and edges with no provider, names the nodes by the default caption and keeps its fly help under its own key", async () => {
    const { GraphView3D: BareGraphView3D } = await import("../../src/graph3d/GraphView3D.js");
    render(<BareGraphView3D nodes={graph.nodes} edges={graph.edges} />);
    await vi.waitFor(() => expect(scene.current).not.toBeNull());
    expect(scene.nodes.map((n) => n.id).sort()).toEqual(["a", "b", "c"]);
    expect(scene.edges).toEqual([["a", "b"]]);
    expect(Object.fromEntries(scene.nodes.map((n) => [n.id, n.label]))).toEqual({ a: "Richard", b: "Pied Piper", c: "Dinesh" });
    // A bare view leaves the page's theme alone
    expect(document.documentElement.dataset.theme).toBeUndefined();
    fireEvent.click(screen.getByRole("button", { name: "Fly" }));
    const help = await screen.findByRole("dialog", { name: FLY_HELP });
    fireEvent.keyDown(help, { key: "Escape" });
    await vi.waitFor(() => expect(localStorage.getItem("kosmeo-view-fly-help")).toBe("1"));
    await act(async () => {});
  });

  it("says so in its own words without nodes, or with none", async () => {
    const { GraphView3D: BareGraphView3D } = await import("../../src/graph3d/GraphView3D.js");
    const { VIEW_NOTES } = await import("../../src/graph/texts.js");
    const view = render(<BareGraphView3D />);
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.empty);
    view.rerender(<BareGraphView3D nodes={[]} edges={[]} />);
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.noGraph);
    // A note given as undefined keeps its default; one given replaces it
    view.rerender(<BareGraphView3D nodes={[]} edges={[]} notes={{ noGraph: undefined }} />);
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.noGraph);
    view.rerender(<BareGraphView3D nodes={[]} edges={[]} notes={{ noGraph: "Nothing here." }} />);
    expect(screen.getByRole("status")).toHaveTextContent("Nothing here.");
    // A placeholder takes the graph's place, 0 included
    view.rerender(<BareGraphView3D nodes={graph.nodes} edges={graph.edges} placeholder={0} />);
    expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "idle");
    expect(document.querySelector(".gu-graph3d")).toHaveTextContent(/^0$/);
  });
});

describe("GraphView3D with positionOf", () => {
  it("draws a graph of located nodes at once, without a layout", async () => {
    const ready = vi.fn();

    view(ready, { ...citiesGraph(), positionOf: locationOf });
    await vi.waitFor(() => expect(ready).toHaveBeenCalled());

    expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "done");
    expect((ready.mock.calls[0][0] as GraphView3DApi).positions().size).toBe(16);
    expect((ready.mock.calls[0][0] as GraphView3DApi).drawing()).toMatchObject({ run: null });
  });

  it("puts the nodes without a location among the others, and says how many are in another system", async () => {
    const ready = vi.fn();
    const { nodes, edges } = peopleInCities();
    const desk = { id: "desk", labels: ["Desk"], properties: { location: { $point: { crs: "cartesian", x: 1, y: 2 } } } };

    view(ready, { nodes: [...nodes, desk], edges, positionOf: locationOf });
    await vi.waitFor(() => expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-layout", "done"));

    const placed = (ready.mock.calls[0][0] as GraphView3DApi).positions();
    expect([placed.has("Alix"), placed.has("desk")]).toEqual([true, true]);
    expect(screen.getByText(VIEW_NOTES.elsewhere(1))).toBeInTheDocument();
  });

  it("lays the others out with multilevel and stress, which hold located nodes in 3D, and with classic and a note under tree", async () => {
    const people = peopleInCities();
    scene.layouts.length = 0;
    for (const [at, layout] of (["multilevel", "stress"] as const).entries()) {
      const one = view(undefined, { ...people, positionOf: locationOf, layout });
      await vi.waitFor(() => expect(scene.layouts).toHaveLength(at + 1));
      expect(scene.layouts[at].preset).toBe(layout);
      expect(screen.queryByText(/can't hold located nodes/)).toBeNull();
      one.unmount();
    }

    view(undefined, { ...people, positionOf: locationOf, layout: "tree" });
    await vi.waitFor(() => expect(scene.layouts).toHaveLength(3));
    expect(scene.layouts[2].preset).toBe("classic");
    expect(screen.getByText(VIEW_NOTES.locatedLayout("cone"))).toBeInTheDocument();
  });
});
