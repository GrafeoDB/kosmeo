import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ViewCoverContext } from "../../src/page/host.js";
import { CategoryProvider, GraphView, ThemeProvider, VIEW_NOTES, type GraphData, type GraphViewApi, type GraphViewProps } from "../../src/index.js";

// GraphView with a renderer the test controls: jsdom has no WebGL, so the real one never starts here
type Handler = (event: { node: string }) => void;
const fake = vi.hoisted(() => ({
  fail: null as null | ((stage: HTMLElement) => void),
  // The latest handler per event, and every handler still bound
  handlers: new Map<string, Handler>(),
  listeners: new Map<string, Set<Handler>>(),
  layouts: 0,
  // What the renderer was told to select, one list per graph it was given (swap), newest last
  selects: [] as (string | null)[][],
  // Every camera move: a fit or a pan
  moves: 0,
  // The caption font the newest renderer was started with
  font: "",
  camera: null as null | { state: { x: number; y: number; ratio: number; angle: number } },
  // A test may hold animations open (finished by `ease`, the newest one), and clamp each move as Sigma's bounds would
  holdEases: false,
  ease: null as null | (() => void),
  clamp: null as null | ((s: { x: number; y: number; ratio: number; angle: number }) => { x: number; y: number; ratio: number; angle: number }),
  // What the renderer reads its label placement from, and how often it was told to place labels again
  live: null as null | { current: { obstacles?: [number, number, number, number][]; captions?: boolean } },
  relabels: 0,
  refreshes: 0,
  // The density pass is still due (the renderer's inkPending)
  inking: false,
  // Worker layout runs, newest last: what they were started with, and whether they still run
  runs: [] as { detached: boolean; running: boolean; stop(): void }[],
  kills: 0,
  // Renderers started, and whether the newest one's WebGL context is lost
  created: 0,
  lost: false,
  // Where every node shows on the stage, for a test that needs it in view or under a cover (null: the framed point)
  nodeAt: null as null | { x: number; y: number },
  // Each node's display data by id, for a test that needs nodes apart (null: every node at the framed centre)
  display: null as null | Map<string, { x: number; y: number; size: number }>,
}));

vi.mock("../../src/graph/renderer.js", () => ({
  createRenderer: (_graph: unknown, stage: HTMLElement, family: string, live: typeof fake.live, weight?: string) => {
    fake.font = `${weight ?? "500"} ${family}`;
    if (fake.fail) fake.fail(stage);
    fake.created++;
    fake.lost = false;
    fake.live = live;
    // The camera's listeners count with the renderer's, under "camera:<event>"
    // The camera keeps the last state it was moved to, as Sigma's does at the end of an animation
    type State = { x: number; y: number; ratio: number; angle: number };
    const camera: { state: State; [key: string]: unknown } = {
      state: { x: 0.5, y: 0.5, ratio: 1, angle: 0 },
      on: (event: string, fn: Handler) => void fake.listeners.set(`camera:${event}`, (fake.listeners.get(`camera:${event}`) ?? new Set()).add(fn)),
      removeListener: (event: string, fn: Handler) => void fake.listeners.get(`camera:${event}`)?.delete(fn),
      getState: () => ({ ...camera.state }),
      // Only a held ease is still under way
      isAnimating: () => fake.ease !== null,
      setState: (s: Partial<State>) => move(s),
      animate: (s: Partial<State>) => {
        if (!fake.holdEases) return Promise.resolve(move(s));
        // As Sigma's: a new animation settles the one running, leaving the camera where it is
        settle?.();
        fake.moves++;
        return new Promise<void>((resolve) => {
          settle = () => {
            settle = null;
            fake.ease = null;
            resolve();
          };
          fake.ease = () => {
            const done = settle;
            camera.state = clamped({ ...camera.state, ...s });
            done?.();
          };
        });
      },
    };
    let settle: (() => void) | null = null;
    const clamped = (s: State) => (fake.clamp ? fake.clamp(s) : s);
    const move = (s: Partial<State>) => {
      fake.moves++;
      camera.state = clamped({ ...camera.state, ...s });
    };
    fake.camera = camera;
    const sigma = {
      on: (event: string, fn: Handler) => {
        fake.handlers.set(event, fn);
        fake.listeners.set(event, (fake.listeners.get(event) ?? new Set()).add(fn));
      },
      removeListener: (event: string, fn: Handler) => void fake.listeners.get(event)?.delete(fn),
      kill: () => void fake.kills++,
      resize: () => {},
      refresh: () => void fake.refreshes++,
      getSetting: () => false,
      setSetting: () => {},
      getCamera: () => camera,
      getNodeDisplayData: (id: string) => fake.display?.get(id) ?? { x: 0.5, y: 0.5, size: 4 },
      getNodeState: () => ({}),
      framedGraphToViewport: (p: { x: number; y: number }) => fake.nodeAt ?? p,
      viewportToFramedGraph: (p: { x: number; y: number }) => p,
      getBBox: () => ({ x: [0, 1], y: [0, 1] }),
      getCustomBBox: () => null,
    };
    let selected: (string | null)[] = [];
    return {
      sigma,
      swap: () => fake.selects.push((selected = [])),
      lost: () => fake.lost,
      select: (id: string | null) => selected.push(id),
      placeLabels: () => {},
      relabel: () => void fake.relabels++,
      frame: () => {},
      natural: () => {},
      captionWidth: () => 0,
      drawSwapped: () => {},
      reink: () => {},
      inkPending: () => fake.inking,
    };
  },
}));

/** Calls every handler still bound for `event`, as Sigma emits it. */
const emit = (event: string) => fake.listeners.get(event)?.forEach((fn) => fn({ node: "" }));
const bound = () => new Map([...fake.listeners].map(([event, fns]) => [event, fns.size]));
// The layouts this thread runs at once (a circle, random), counted
vi.mock("../../src/graph/layouts.js", async (original) => {
  const real = await original<typeof import("../../src/graph/layouts.js")>();
  return {
    ...real,
    circularLayout: (...args: Parameters<typeof real.circularLayout>) => {
      fake.layouts++;
      real.circularLayout(...args);
    },
    randomLayout: (...args: Parameters<typeof real.randomLayout>) => {
      fake.layouts++;
      real.randomLayout(...args);
    },
  };
});
vi.mock("../../src/graph/layout.js", async (original) => {
  const real = await original<typeof import("../../src/graph/layout.js")>();
  return {
    ...real,
    // jsdom has no Worker: a run the test stops, as the cap would; kosmeo's the same
    startEngineLayout: (_graph: unknown, _preset: string, onStop: () => void, _cap?: number, options?: { detached?: boolean }) => {
      const run = {
        detached: options?.detached ?? false,
        running: true,
        stop() {
          if (!run.running) return;
          run.running = false;
          onStop();
        },
      };
      fake.runs.push(run);
      return { isRunning: () => run.running, stop: () => run.stop(), reveal: () => {} };
    },
  };
});

beforeEach(() => {
  fake.fail = null;
  fake.holdEases = false;
  fake.ease = null;
  fake.clamp = null;
  fake.handlers.clear();
  fake.layouts = 0;
  fake.selects = [];
  fake.moves = 0;
  fake.live = null;
  fake.relabels = 0;
  fake.refreshes = 0;
  fake.inking = false;
  fake.runs = [];
  fake.kills = 0;
  fake.listeners.clear();
  fake.created = 0;
  fake.lost = false;
});
afterEach(cleanup);

const pipers: GraphData = {
  nodes: [
    { id: "richard", labels: ["Person"], properties: { name: "Richard" } },
    { id: "pied-piper", labels: ["Company"], properties: { name: "Pied Piper" } },
  ],
  edges: [{ id: "e", type: "FOUNDED", source: "richard", target: "pied-piper", properties: {} }],
};
// The next query's result has Richard too, where a carried-over selection would show
const next: GraphData = {
  ...pipers,
  nodes: [pipers.nodes[0], { id: "gavin", labels: ["Person"], properties: { name: "Gavin" } }],
  edges: [],
};

/** A stage with a size, so the fit after the layout really runs. */
const sized = () => {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    return DOMRect.fromRect(this.classList.contains("gu-graph-stage") ? { x: 0, y: 0, width: 800, height: 600 } : { width: 0, height: 0 });
  });
};

function ui(props: GraphViewProps) {
  return (
    <ThemeProvider>
      <CategoryProvider>
        <GraphView {...props} />
      </CategoryProvider>
    </ThemeProvider>
  );
}

describe("GraphView with its renderer", () => {
  it("a mounted view watches presses on its stage; once it goes, no press is kept", async () => {
    const { pressedGraph } = await import("../../src/page/press.js");
    const view = render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    const stage = document.querySelector(".gu-graph-stage")!;
    stage.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(pressedGraph()).toBe(document.querySelector(".gu-graph-focus"));
    view.unmount();
    expect(pressedGraph()).toBeNull();
  });

  it("onReady hands out focusTarget: an inner group named Graph canvas that takes focus, apart from the stage", async () => {
    let api: GraphViewApi | null = null;
    render(ui({ ...pipers, layout: "circular", onReady: (ready) => (api = ready) }));
    await waitFor(() => expect(api).not.toBeNull());
    const target = api!.focusTarget();
    expect(target).toBe(screen.getByRole("group", { name: "Graph canvas" }));
    // No empty landmark
    expect(screen.queryByRole("region")).toBeNull();
    expect(target).toHaveAttribute("tabindex", "0");
    // The root takes no focus, and a click on the stage cannot reach the target: it is not inside it
    const root = document.querySelector(".gu-graph")!;
    expect(root).not.toHaveAttribute("tabindex");
    expect(target).not.toBe(root);
    expect(target.contains(document.querySelector(".gu-graph-stage"))).toBe(false);
    act(() => target.focus());
    expect(target).toHaveFocus();
  });

  it("shows each new result, also one after a written state, in its one renderer: one layer, nothing killed", async () => {
    const { rerender } = render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(fake.selects).toHaveLength(1));
    const layer = document.querySelector(".gu-graph-layer");
    rerender(ui({ ...next, layout: "circular" }));
    await waitFor(() => expect(fake.selects).toHaveLength(2));
    rerender(ui({ ...next, placeholder: <p>Running</p>, layout: "circular" }));
    expect(document.querySelector(".gu-graph-layer")).toBeNull();
    rerender(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(fake.selects).toHaveLength(3));
    expect(fake.created).toBe(1);
    expect(fake.kills).toBe(0);
    // The same layer, moved into the new stage
    expect(document.querySelectorAll(".gu-graph-layer")).toHaveLength(1);
    expect(document.querySelector(".gu-graph-stage > .gu-graph-layer")).toBe(layer);
  });

  it("after a written state, the layer shows once the renderer has drawn the new result, so the last one does not show again", async () => {
    const { rerender } = render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(fake.selects).toHaveLength(1));
    const layer = document.querySelector<HTMLElement>(".gu-graph-layer")!;
    rerender(ui({ ...pipers, placeholder: <p>Running</p>, layout: "circular" }));
    rerender(ui({ ...next, layout: "circular" }));
    expect(layer.style.visibility).toBe("hidden");
    await waitFor(() => expect(fake.selects).toHaveLength(2));
    expect(layer.style.visibility).toBe("hidden");
    act(() => emit("afterRender"));
    expect(layer.style.visibility).toBe("");
  });

  it("binds no more handlers to its renderer with each result", async () => {
    const { rerender } = render(ui({ ...pipers, layout: "circular", onSelect: () => {} }));
    await waitFor(() => expect(fake.selects).toHaveLength(1));
    const once = bound();
    expect(once.get("clickNode")).toBe(1);
    expect(once.get("afterRender")).toBe(1);
    // The connect line follows the camera
    expect(once.get("camera:updated")).toBe(1);
    rerender(ui({ ...next, layout: "circular", onSelect: () => {} }));
    await waitFor(() => expect(fake.selects).toHaveLength(2));
    rerender(ui({ ...pipers, placeholder: <p>Running</p>, layout: "circular", onSelect: () => {} }));
    rerender(ui({ ...pipers, layout: "circular", onSelect: () => {} }));
    await waitFor(() => expect(fake.selects).toHaveLength(3));
    expect(bound()).toEqual(once);
  });

  it("unmounted while its renderer starts, builds none", async () => {
    const { unmount } = render(ui({ ...pipers, layout: "circular" }));
    unmount();
    // Past the renderer chunk, the font and the task the start waits for
    await act(() => new Promise((done) => setTimeout(done, 50)));
    expect(fake.created).toBe(0);
    expect(fake.kills).toBe(0);
  });

  it("kills its renderer when the view goes", async () => {
    const { unmount } = render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(fake.selects).toHaveLength(1));
    unmount();
    await waitFor(() => expect(fake.kills).toBe(1));
  });

  it("starts a new renderer for the next result when the WebGL context was lost and not restored", async () => {
    const { rerender } = render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(fake.selects).toHaveLength(1));
    fake.lost = true;
    rerender(ui({ ...next, layout: "circular" }));
    await waitFor(() => expect(fake.selects).toHaveLength(2));
    expect(fake.created).toBe(2);
    expect(fake.kills).toBe(1);
    expect(document.querySelectorAll(".gu-graph-layer")).toHaveLength(1);
  });

  it("lifts its floating controls above what covers the bottom of the stage", async () => {
    const at = (cover: number) => <ViewCoverContext.Provider value={cover}>{ui({ ...pipers, layout: "circular" })}</ViewCoverContext.Provider>;
    const { rerender } = render(at(0));
    const root = document.querySelector<HTMLElement>(".gu-graph")!;
    expect(root.style.getPropertyValue("--gu-graph-cover")).toBe("0px");
    rerender(at(240));
    expect(root.style.getPropertyValue("--gu-graph-cover")).toBe("240px");
  });

  it("its own selection belongs to one result: a new result starts with none", async () => {
    const onSelect = vi.fn();
    const { rerender } = render(ui({ ...pipers, layout: "circular", onSelect }));
    await waitFor(() => expect(fake.handlers.has("clickNode")).toBe(true));
    fake.handlers.get("clickNode")!({ node: "richard" });
    await waitFor(() => expect(onSelect).toHaveBeenCalledWith("richard"));
    rerender(ui({ ...next, layout: "circular", onSelect }));
    await waitFor(() => expect(fake.selects).toHaveLength(2));
    // The new result's renderer starts with nothing selected, and stays so
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(fake.selects[1].every((id) => id === null)).toBe(true);
  });

  it("a new result is painted without redrawing the last result's renderer", async () => {
    const { rerender } = render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    // Whatever the first result still had queued has run
    await act(() => new Promise((done) => setTimeout(done, 20)));
    const before = fake.refreshes;
    // The repaint for the new graph runs while the old renderer is still the view's: it must not refresh that one
    rerender(ui({ ...next, layout: "circular" }));
    expect(fake.refreshes).toBe(before);
    // The new result's renderer still starts
    await waitFor(() => expect(fake.selects).toHaveLength(2));
  });

  it("under StrictMode the layout of a graph runs once", async () => {
    render(<StrictMode>{ui({ ...pipers, layout: "circular" })}</StrictMode>);
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(fake.layouts).toBe(1);
  });

  it("a new layout for the same result lays it out again", async () => {
    const { rerender } = render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(fake.layouts).toBe(1));
    rerender(ui({ ...pipers, layout: "random" }));
    await waitFor(() => expect(fake.layouts).toBe(2));
  });

  it("a renderer that fails part way leaves no canvas behind and shows the WebGL note, without console errors", async () => {
    const errors = vi.spyOn(console, "error");
    fake.fail = (stage) => {
      // Sigma adds its canvases before it asks for a WebGL context
      stage.appendChild(document.createElement("canvas"));
      throw new Error("WebGL unavailable");
    };
    render(ui({ ...pipers, layout: "circular" }));
    expect(await screen.findByText(VIEW_NOTES.noWebgl)).toBeInTheDocument();
    expect(document.querySelector(".gu-graph-stage")!.children).toHaveLength(0);
    expect(errors).not.toHaveBeenCalled();
    errors.mockRestore();
  });

  it("coming back from a page does not pan the selected node again, as if the drawer had just opened", async () => {
    // The stage's size, as the browser lays it out: 0 by 0 while a page shows over the workbench
    const size = { width: 390, height: 600 };
    const stage = (el: Element) => el.classList.contains("gu-graph-stage");
    const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
      return stage(this) ? size.width : 0;
    });
    const height = vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(function (this: HTMLElement) {
      return stage(this) ? size.height : 0;
    });
    const at = (cover: number) => (
      <ViewCoverContext.Provider value={cover}>{ui({ ...pipers, layout: "circular", selectedId: "richard" })}</ViewCoverContext.Provider>
    );
    const { rerender } = render(at(300));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    // The fit, then the pan of the opened drawer
    await waitFor(() => expect(fake.moves).toBe(2));

    // A page shows: the stage and the drawer have no size; then the workbench is back, the node still in view
    size.width = 0;
    size.height = 0;
    rerender(at(0));
    size.width = 390;
    size.height = 600;
    rerender(at(300));
    expect(fake.moves).toBe(2);

    // Closing the drawer and opening it again still pans
    rerender(at(0));
    rerender(at(300));
    expect(fake.moves).toBe(3);
    width.mockRestore();
    height.mockRestore();
  });

  describe("a drawer that changes height", () => {
    // The stage's size, as the browser lays it out; the fake maps graph to viewport one to one, so the node
    // (0.5, 0.5) sits at the middle (195, h / 2) of the graph above the drawer when the camera is at (1 - 195, 1 - h / 2)
    const size = { width: 390, height: 600 };
    const centredOver = (visible: number) => ({ x: 1 - size.width / 2, y: 1 - visible / 2 });
    const at = (cover: number, selectedId = "richard") => (
      <ViewCoverContext.Provider value={cover}>{ui({ ...pipers, layout: "circular", selectedId })}</ViewCoverContext.Provider>
    );
    const isStage = (el: Element) => el.classList.contains("gu-graph-stage");
    beforeEach(() => {
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
        return isStage(this) ? size.width : 0;
      });
      vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(function (this: HTMLElement) {
        return isStage(this) ? size.height : 0;
      });
    });
    afterEach(() => {
      vi.restoreAllMocks();
      vi.unstubAllGlobals();
    });
    /** Renders with the drawer open at `cover`, once the fit and the drawer's pan are done. */
    async function opened(cover: number) {
      const view = render(at(cover));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(fake.moves).toBe(2));
      return view;
    }

    it("a drawer that opens, folds or resizes refits while the camera is where the fit put it; once moved, it stays", async () => {
      const at = (cover: number) => <ViewCoverContext.Provider value={cover}>{ui({ ...pipers, layout: "circular" })}</ViewCoverContext.Provider>;
      const view = render(at(300));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(fake.moves).toBeGreaterThan(0));
      const fitted = fake.moves;
      // The drawer folds after the fit (a run that came back with a graph): the camera fits again
      view.rerender(at(33));
      await waitFor(() => expect(fake.moves).toBe(fitted + 1));
      // The user pans: a later drawer change leaves the camera alone
      fake.camera!.state = { ...fake.camera!.state, x: 0.2 };
      view.rerender(at(200));
      await new Promise((r) => setTimeout(r, 50));
      expect(fake.moves).toBe(fitted + 1);
      expect(fake.camera!.state.x).toBe(0.2);
    });

    /** A view with nothing selected (or `selectedId`) fitted under `cover`, the fit done. */
    async function fittedAt(cover: number, selectedId: string | null = null) {
      const view = (c: number) => <ViewCoverContext.Provider value={c}>{ui({ ...pipers, layout: "circular", selectedId })}</ViewCoverContext.Provider>;
      const rendered = render(view(cover));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(fake.moves).toBeGreaterThan(0));
      return { moves: fake.moves, change: (c: number) => rendered.rerender(view(c)) };
    }
    const settle = () => new Promise((r) => setTimeout(r, 50));

    it("a page over the view (no stage size, no cover) and back moves the camera neither way", async () => {
      const { moves, change } = await fittedAt(300);
      size.width = 0;
      size.height = 0;
      change(0);
      await settle();
      size.width = 390;
      size.height = 600;
      change(300);
      await settle();
      expect(fake.moves).toBe(moves);
    });

    it("a selection kept from an earlier result does not stop the refit", async () => {
      const { moves, change } = await fittedAt(300, "ghost");
      change(33);
      await waitFor(() => expect(fake.moves).toBe(moves + 1));
    });

    it("a drawer change during the fit's own ease refits; one during the user's own zoom does not", async () => {
      fake.holdEases = true;
      try {
        // Fit eases (reduced motion off), and the ease is held open
        const { change } = await fittedAt(300);
        act(() => screen.getByRole("button", { name: "Fit to view" }).click());
        expect(fake.ease).not.toBeNull();
        const during = fake.moves;
        change(200);
        await waitFor(() => expect(fake.moves).toBe(during + 1));
        fake.ease!();
        await settle();
        // The user's own zoom, under way (Sigma's wheel animation): the camera has left the fit's place
        const before = fake.moves;
        fake.camera!.state = { ...fake.camera!.state, ratio: 0.6 };
        fake.ease = () => {};
        change(33);
        await settle();
        expect(fake.moves).toBe(before);
      } finally {
        fake.holdEases = false;
        fake.ease = null;
      }
    });

    it("a drawer change in the first frame of the user's zoom, before the camera moved, does not refit", async () => {
      const { moves, change } = await fittedAt(300);
      // A zoom button's animation is under way, but Sigma moves the camera only on its next frame
      fake.ease = () => {};
      try {
        change(33);
        await settle();
        expect(fake.moves).toBe(moves);
      } finally {
        fake.ease = null;
      }
    });

    it("hiding a category after the fit leaves the camera where the user put it", async () => {
      const view = render(<ViewCoverContext.Provider value={0}>{ui({ ...pipers, layout: "circular", hiddenCategories: [] })}</ViewCoverContext.Provider>);
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(fake.moves).toBeGreaterThan(0));
      const before = fake.moves;
      // A new array each time, as an app that builds it inline passes
      view.rerender(<ViewCoverContext.Provider value={0}>{ui({ ...pipers, layout: "circular", hiddenCategories: ["Company"] })}</ViewCoverContext.Provider>);
      view.rerender(<ViewCoverContext.Provider value={0}>{ui({ ...pipers, layout: "circular", hiddenCategories: ["Company"] })}</ViewCoverContext.Provider>);
      await new Promise((r) => setTimeout(r, 50));
      expect(fake.moves).toBe(before);
    });

    it("a selected relationship pans to the middle above the drawer, as a node does", async () => {
      render(at(300, "e"));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(fake.moves).toBe(2));
      // Its two ends both sit at (0.5, 0.5) in the fake, so its middle does too
      expect(fake.camera!.state).toMatchObject(centredOver(300));
    });

    it("keeps the node it centred in the middle above it, unless the camera moved since", async () => {
      const { rerender } = await opened(300);
      expect(fake.camera!.state).toMatchObject(centredOver(300));

      // The drawer grows: the node, still in view, moves to the middle of the smaller part above it
      rerender(at(360));
      await waitFor(() => expect(fake.moves).toBe(3));
      expect(fake.camera!.state).toMatchObject(centredOver(240));

      // The user pans away; a later change of the drawer's height leaves the camera where the user put it
      fake.camera!.state = { ...fake.camera!.state, x: -100, y: -50 };
      rerender(at(320));
      await act(async () => {});
      expect(fake.moves).toBe(3);
      expect(fake.camera!.state).toMatchObject({ x: -100, y: -50 });
    });

    it("a change mid-ease re-centres on the latest height, and an ease that bounds clamped still counts", async () => {
      fake.holdEases = true;
      fake.clamp = (s) => ({ ...s, y: Math.max(s.y, -130) });
      const { rerender } = await opened(300);
      // The drawer's pan is still easing: the camera is not at its aim yet
      expect(fake.ease).not.toBeNull();
      expect(fake.camera!.state).not.toMatchObject(centredOver(300));
      rerender(at(360));
      await waitFor(() => expect(fake.moves).toBe(3));
      await act(async () => fake.ease!());
      expect(fake.camera!.state).toMatchObject(centredOver(240));

      // The drawer shrinks back: the ease ends clamped (its aim, y = -149, is under the bound), and the next change
      // still re-centres from there
      rerender(at(300));
      await waitFor(() => expect(fake.moves).toBe(4));
      await act(async () => fake.ease!());
      expect(fake.camera!.state).toMatchObject({ x: centredOver(300).x, y: -130 });
      rerender(at(360));
      await waitFor(() => expect(fake.moves).toBe(5));
      await act(async () => fake.ease!());
      expect(fake.camera!.state).toMatchObject(centredOver(240));
    });

    it("under reduced motion, compares with the camera's state after the move, which bounds may have clamped", async () => {
      vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), addEventListener() {}, removeEventListener() {} }));
      fake.clamp = (s) => ({ ...s, y: Math.max(s.y, -130) });
      const { rerender } = await opened(300);
      // The aim (y = -149) was clamped
      expect(fake.camera!.state).toMatchObject({ x: centredOver(300).x, y: -130 });
      rerender(at(360));
      await waitFor(() => expect(fake.moves).toBe(3));
      expect(fake.camera!.state).toMatchObject(centredOver(240));
    });

    it("a folded header that covered the stage before the selection is no opening: a node or relationship in view stays, one under it pans", async () => {
      // The simple shell's folded results header: 33px covered from the start, nothing selected
      const header = (selectedId: string | null) => (
        <ViewCoverContext.Provider value={33}>{ui({ ...pipers, layout: "circular", selectedId })}</ViewCoverContext.Provider>
      );
      const { rerender } = render(header(null));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(fake.moves).toBeGreaterThan(0));
      try {
        // The nodes in view, off the middle
        fake.nodeAt = { x: 100, y: 200 };
        const before = fake.moves;
        rerender(header("richard"));
        await settle();
        rerender(header("e"));
        await settle();
        expect(fake.moves).toBe(before);
        // A node under the header (y 590 of 600) pans to the middle of what shows above it
        fake.nodeAt = { x: 195, y: 590 };
        rerender(header("pied-piper"));
        await waitFor(() => expect(fake.moves).toBe(before + 1));
        expect(fake.camera!.state).toMatchObject(centredOver(567));
      } finally {
        fake.nodeAt = null;
      }
    });

    it("does not re-centre another selection from the record of the node it centred", async () => {
      const { rerender } = await opened(300);
      // Pied Piper is in view: selecting it moves nothing, and the record still names Richard
      rerender(at(300, "pied-piper"));
      await act(async () => {});
      expect(fake.moves).toBe(2);
      rerender(at(360, "pied-piper"));
      await act(async () => {});
      expect(fake.moves).toBe(2);
    });
  });

  it("the look props: a surface stage marks the view, and sans captions start the renderer in the body family at 400", async () => {
    render(ui({ ...pipers, layout: "circular", stage: "surface", labelFont: "sans" }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(document.querySelector(".gu-graph")).toHaveAttribute("data-stage", "surface");
    // jsdom resolves no custom properties: the family falls back to the generic one
    expect(fake.font).toBe("400 sans-serif");
    cleanup();
    render(ui({ ...pipers, layout: "circular" }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(document.querySelector(".gu-graph")).not.toHaveAttribute("data-stage");
    expect(fake.font).toBe("500 monospace");
  });

  describe("the api for placement and tests", () => {
    afterEach(() => {
      vi.restoreAllMocks();
      vi.unstubAllGlobals();
    });
    const ready = () => {
      const got: { api: GraphViewApi | null } = { api: null };
      return { got, onReady: (api: GraphViewApi | null) => void (api && (got.api = api)) };
    };

    it("screenOf gives a node's place in window pixels, and null for a node the graph does not have", async () => {
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        return DOMRect.fromRect(this.classList.contains("gu-graph-stage") ? { x: 100, y: 40, width: 800, height: 600 } : { width: 0, height: 0 });
      });
      const { got, onReady } = ready();
      render(ui({ ...pipers, layout: "circular", onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      // The fake draws every node at (0.5, 0.5) of the stage, one to one
      expect(got.api!.screenOf("richard")).toEqual({ x: 100.5, y: 40.5 });
      expect(got.api!.screenOf("nobody")).toBeNull();
    });

    it("layoutState is running, then done; behind the layout note it is held", async () => {
      const { got, onReady } = ready();
      const view = render(ui({ ...pipers, onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      expect(got.api!.layoutState()).toBe("running");
      act(() => fake.runs.at(-1)!.stop());
      expect(got.api!.layoutState()).toBe("done");
      view.unmount();

      vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), addEventListener() {}, removeEventListener() {} }));
      got.api = null;
      render(ui({ ...pipers, onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      expect(got.api!.layoutState()).toBe("held");
    });

    const pending = async (promise: Promise<unknown>, ms = 60) => {
      let done = false;
      void promise.then(
        () => void (done = true),
        () => void (done = true),
      );
      await new Promise((r) => setTimeout(r, ms));
      return !done;
    };

    it("settled waits for the fit's ease after a worker layout, not only for the layout", async () => {
      sized();
      fake.holdEases = true;
      const { got, onReady } = ready();
      render(ui({ ...pipers, onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      const settled = got.api!.settled();
      act(() => fake.runs.at(-1)!.stop());
      await waitFor(() => expect(fake.ease).not.toBeNull());
      expect(await pending(settled)).toBe(true);
      await act(async () => fake.ease!());
      await expect(settled).resolves.toBeUndefined();
    });

    it("settled waits for the density pass, so drawing() and a screenshot see the final drawing", async () => {
      sized();
      fake.inking = true;
      const { got, onReady } = ready();
      render(ui({ ...pipers, onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      const settled = got.api!.settled();
      act(() => fake.runs.at(-1)!.stop());
      expect(await pending(settled)).toBe(true);
      fake.inking = false;
      await expect(settled).resolves.toBeUndefined();
    });

    it("settled waits while the stage has no size to fit the graph in", async () => {
      const { got, onReady } = ready();
      render(ui({ ...pipers, onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      const settled = got.api!.settled();
      act(() => fake.runs.at(-1)!.stop());
      expect(got.api!.layoutState()).toBe("done");
      expect(await pending(settled)).toBe(true);
    });

    it("a pending settled rejects at once when the view goes, also with no frame to come, with an Error named GraphViewGone", async () => {
      const { got, onReady } = ready();
      const view = render(ui({ ...pipers, onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      // A page out of view: no frame comes
      vi.stubGlobal("requestAnimationFrame", () => 0);
      const settled = got.api!.settled();
      view.unmount();
      await expect(settled).rejects.toMatchObject({ name: "GraphViewGone", message: "The graph view is gone" });
    });

    it("settled resolves once the layout is done and the camera is still, and rejects when the view goes", async () => {
      sized();
      const { got, onReady } = ready();
      const view = render(ui({ ...pipers, onReady }));
      await waitFor(() => expect(got.api).not.toBeNull());
      let done = false;
      const settled = got.api!.settled().then(() => void (done = true));
      await new Promise((r) => setTimeout(r, 50));
      expect(done).toBe(false);
      act(() => fake.runs.at(-1)!.stop());
      await settled;
      expect(done).toBe(true);

      const waiting = got.api!.settled();
      await expect(waiting).resolves.toBeUndefined();
      view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, onReady }));
      const old = got.api!;
      await waitFor(() => expect(got.api).not.toBe(old));
      await expect(old.settled()).rejects.toThrow("The graph view is gone");
      const pending = got.api!.settled();
      view.unmount();
      await expect(pending).rejects.toThrow("The graph view is gone");
    });
  });

  it("a held layout under StrictMode: the first run is stopped, the second shows the graph once, refreshed, when it stops", async () => {
    // Reduced motion: the layout runs in the worker, held with the stage hidden
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), addEventListener() {}, removeEventListener() {} }));
    render(<StrictMode>{ui({ ...pipers })}</StrictMode>);
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "running"));
    const stage = document.querySelector<HTMLElement>(".gu-graph-stage")!;
    expect(stage.style.visibility).toBe("hidden");
    // Every run is held on a copy; only the last one still runs
    expect(fake.runs.length).toBeGreaterThan(0);
    expect(fake.runs.every((run) => run.detached)).toBe(true);
    expect(fake.runs.filter((run) => run.running)).toHaveLength(1);
    expect(fake.runs.at(-1)!.running).toBe(true);

    const before = fake.refreshes;
    act(() => fake.runs.at(-1)!.stop());
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(stage.style.visibility).toBe("");
    expect(fake.refreshes).toBeGreaterThan(before);
    vi.unstubAllGlobals();
  });

  describe("the fit with a lower layer (2.5D)", () => {
    beforeEach(() => {
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        return this.matches(".gu-graph-stage")
          ? DOMRect.fromRect({ x: 0, y: 0, width: 800, height: 600 })
          : DOMRect.fromRect({ x: 0, y: 0, width: 0, height: 0 });
      });
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
      vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
      // Richard well inside the stage; Pied Piper far off it
      fake.display = new Map([
        ["richard", { x: 300, y: 250, size: 4 }],
        ["pied-piper", { x: 5000, y: 5000, size: 4 }],
      ]);
    });
    afterEach(() => {
      fake.display = null;
      vi.restoreAllMocks();
    });

    // Pied Piper on the lower layer, joined only to Richard
    const lowerPiedPiper = {
      layer: Int8Array.from([0, -1]),
      opacity: Float32Array.from([1, 0.25]),
      derived: new Uint32Array(),
      hidden: { kind: "node" as const, type: "Company", score: 1, candidates: [] },
    };

    async function fitted(props: Partial<GraphViewProps>, layers: boolean) {
      let api: (GraphViewApi & { showLayers(d: typeof lowerPiedPiper): void }) | null = null;
      render(ui({ ...pipers, layout: "circular", onReady: (a) => void (api = a as typeof api), ...props }));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      if (layers) act(() => api!.showLayers(lowerPiedPiper));
      await act(async () => screen.getByRole("button", { name: "Fit to view" }).click());
      return fake.camera!.state;
    }

    it("frames the upper layer only: a lowered node far off the stage does not pull the camera out", async () => {
      expect((await fitted({ hide: "auto" }, true)).ratio).toBe(1);
    });

    it("on one layer the same node does pull the camera out, so the test above is not empty", async () => {
      expect((await fitted({}, false)).ratio).toBeGreaterThan(1);
    });
  });

  describe("the legend's box in label placement", () => {
    // jsdom lays nothing out: the stage and the legend get boxes from the test, and a ResizeObserver the test fires
    const boxes = new Map<string, DOMRect>();
    const observers: { fire: () => void; watched: Element[] }[] = [];
    beforeEach(() => {
      boxes.clear();
      observers.length = 0;
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        const key = [...boxes.keys()].find((sel) => this.matches(sel));
        return key ? boxes.get(key)! : DOMRect.fromRect({ x: 0, y: 0, width: 0, height: 0 });
      });
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
      vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
      vi.stubGlobal(
        "ResizeObserver",
        class {
          watched: Element[] = [];
          constructor(fn: () => void) {
            observers.push({ fire: () => fn(), watched: this.watched });
          }
          observe(el: Element) {
            this.watched.push(el);
          }
          disconnect() {}
        },
      );
    });
    afterEach(() => {
      vi.restoreAllMocks();
      vi.unstubAllGlobals();
    });

    it("reaches the label placement in stage pixels once the layout is done", async () => {
      boxes.set(".gu-graph-stage", DOMRect.fromRect({ x: 100, y: 50, width: 800, height: 600 }));
      boxes.set(".gu-legend", DOMRect.fromRect({ x: 112, y: 520, width: 160, height: 118 }));
      render(ui({ ...pipers, layout: "circular" }));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      await waitFor(() => expect(fake.live?.current.obstacles).toEqual([[12, 470, 172, 588]]));
      expect(fake.relabels).toBeGreaterThan(0);
    });

    it("follows the legend when it changes size on its own, such as when its font loads late", async () => {
      boxes.set(".gu-graph-stage", DOMRect.fromRect({ x: 0, y: 0, width: 800, height: 600 }));
      boxes.set(".gu-legend", DOMRect.fromRect({ x: 12, y: 520, width: 160, height: 68 }));
      render(ui({ ...pipers, layout: "circular" }));
      await waitFor(() => expect(fake.live?.current.obstacles).toEqual([[12, 520, 172, 588]]));

      // The legend grows (its font arrived) with no new entries, no resize of the stage and no new layout
      boxes.set(".gu-legend", DOMRect.fromRect({ x: 12, y: 500, width: 190, height: 88 }));
      const legend = document.querySelector(".gu-legend")!;
      const watching = observers.filter((o) => o.watched.includes(legend));
      expect(watching.length).toBeGreaterThan(0);
      act(() => watching.forEach((o) => o.fire()));
      expect(fake.live?.current.obstacles).toEqual([[12, 500, 202, 588]]);
    });
  });
});

describe("a search", () => {
  const display = new Map([
    ["richard", { x: 0.1, y: 0.1, size: 4 }],
    ["gavin", { x: 0.5, y: 0.5, size: 4 }],
    ["pied-piper", { x: 0.2, y: 0.7, size: 4 }],
  ]);
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    fake.display = null;
    fake.holdEases = false;
  });
  async function shown(props: Partial<GraphViewProps> = {}) {
    sized();
    fake.display = display;
    const view = render(ui({ ...pipers, layout: "circular", ...props }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    await waitFor(() => expect(fake.moves).toBeGreaterThan(0));
    await act(async () => fake.ease?.());
    return { view, moves: fake.moves, show: (p: Partial<GraphViewProps>) => view.rerender(ui({ ...pipers, layout: "circular", ...p })) };
  }

  it("eases the camera to frame what a new highlight matches", async () => {
    fake.holdEases = true;
    const { moves, show } = await shown();
    show({ highlight: "r" });
    await waitFor(() => expect(fake.moves).toBe(moves + 1));
    expect(fake.ease).not.toBeNull();
  });

  it("under reduced motion the frame is one move at once", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), addEventListener() {}, removeEventListener() {} }));
    const { moves, show } = await shown();
    show({ highlight: "r" });
    await waitFor(() => expect(fake.moves).toBe(moves + 1));
    expect(fake.ease).toBeNull();
  });

  // The camera frames a set of matches once
  it("the same matches under another text, or after a pan, leave the camera", async () => {
    const { show } = await shown();
    show({ highlight: "r" });
    await waitFor(() => expect(fake.moves).toBeGreaterThan(0));
    const framed = fake.moves;
    show({ highlight: "R" });
    fake.camera!.state = { ...fake.camera!.state, x: 0.2 };
    show({ highlight: "r" });
    await new Promise((r) => setTimeout(r, 50));
    expect(fake.moves).toBe(framed);
    expect(fake.camera!.state.x).toBe(0.2);
  });

  it("highlightIndex centres that match in the middle of the stage; the same match again leaves it", async () => {
    const { show } = await shown({ highlight: "r" });
    show({ highlight: "r", highlightIndex: 1 });
    // The fake maps one to one: centred on (400, 300), a node at d sits under a camera at 2d minus the middle
    await waitFor(() => expect(fake.camera!.state).toMatchObject({ x: 2 * 0.2 - 400, y: 2 * 0.7 - 300 }));
    const moves = fake.moves;
    show({ highlight: "r", highlightIndex: 3 });
    await new Promise((r) => setTimeout(r, 50));
    expect(fake.moves).toBe(moves);
  });

  // Hidden matches are not framed
  it("a search whose matches are all hidden leaves the camera", async () => {
    const { moves, show } = await shown({ hiddenCategories: ["Person", "Company"] });
    show({ hiddenCategories: ["Person", "Company"], highlight: "r" });
    await new Promise((r) => setTimeout(r, 50));
    expect(fake.moves).toBe(moves);
  });
});

describe("fit() and the captions", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    fake.holdEases = false;
    fake.ease = null;
  });

  /** A sized view with its layout done, and its API. */
  async function ready(props: Partial<GraphViewProps> = {}) {
    sized();
    let api: GraphViewApi | null = null;
    const view = render(ui({ ...pipers, layout: "circular", onReady: (a) => void (api = a), ...props }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    return { api: () => api!, view };
  }

  it("fit() frames every node as Fit to view does: eased, or at once under reduced motion", async () => {
    const { api } = await ready();
    const away = { x: 3, y: 3, ratio: 9, angle: 0 };
    fake.camera!.state = { ...away };
    await act(async () => screen.getByRole("button", { name: "Fit to view" }).click());
    const framed = { ...fake.camera!.state };
    expect(framed).not.toEqual(away);
    fake.camera!.state = { ...away };
    await act(async () => api().fit());
    expect(fake.camera!.state).toEqual(framed);
    fake.holdEases = true;
    act(() => api().fit());
    expect(fake.ease).not.toBeNull();
    act(() => fake.ease!());
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), addEventListener() {}, removeEventListener() {} }));
    fake.camera!.state = { ...away };
    const moves = fake.moves;
    act(() => api().fit());
    expect(fake.moves).toBe(moves + 1);
    expect(fake.ease).toBeNull();
    expect(fake.camera!.state).toEqual(framed);
  });

  it("showLabels (default true) reaches the renderer; with onShowLabelsChange a Labels switch in the tools says it and calls back", async () => {
    const onShowLabelsChange = vi.fn();
    const { view } = await ready();
    expect(fake.live!.current.captions).toBe(true);
    expect(screen.queryByRole("button", { name: "Labels" })).toBeNull();
    const relabels = fake.relabels;
    view.rerender(ui({ ...pipers, layout: "circular", showLabels: false, onShowLabelsChange, tools: <button type="button">Find</button> }));
    expect(fake.live!.current.captions).toBe(false);
    expect(fake.relabels).toBeGreaterThan(relabels);
    const labels = screen.getByRole("button", { name: "Labels" });
    expect(labels).toHaveAttribute("aria-pressed", "false");
    expect(labels.closest(".gu-graph-tools")).toBe(screen.getByRole("button", { name: "Find" }).closest(".gu-graph-tools"));
    fireEvent.click(labels);
    expect(onShowLabelsChange.mock.calls[0][0]).toBe(true);
  });
});
