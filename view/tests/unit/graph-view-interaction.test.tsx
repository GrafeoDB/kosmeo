import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { MultiDirectedGraph } from "graphology";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, GraphView, ThemeProvider, type GraphViewApi, type GraphViewProps, type GraphData } from "../../src/index.js";
import { EDGE_PICKING_MAX, IGNORE_CLICKS_MS, picksEdges } from "../../src/graph/gestures.js";
import type { Emphasis } from "../../src/graph/renderer.js";
import type { InternalGraphViewApi } from "../../src/graph/GraphView.js";

// GraphView with a renderer the test drives: jsdom has no WebGL. Events go in as Sigma hands them out
type Payload = { node?: string; edge?: string; event?: unknown; preventSigmaDefault?: () => void };
const fake = vi.hoisted(() => ({
  handlers: new Map<string, (payload: Payload) => void>(),
  // What the renderer was told to select and emphasise for the graph it shows, newest call last
  selects: [] as { id: string | null; emphasis?: Emphasis }[],
  settings: new Map<string, unknown>(),
  // What the newest renderer was told to draw as the keyboard cursor, newest call last; and the relationship it is on
  cursors: [] as (string | null)[],
  edgeCursors: [] as (string | null)[],
  // The newest renderer's live settings, which hold the boxes captions keep clear of
  live: null as { current: { obstacles?: number[][] } } | null,
}));

vi.mock("../../src/graph/renderer.js", () => ({
  createRenderer: (_graph: unknown, _layer: unknown, _family: unknown, live: { current: { obstacles?: number[][] } }) => {
    fake.live = live;
    const camera = {
      on: (event: string, fn: (payload: Payload) => void) => fake.handlers.set(`camera:${event}`, fn),
      removeListener: () => {},
      getState: () => ({ x: 0.5, y: 0.5, ratio: 1, angle: 0 }),
      setState: () => {},
      animate: async () => {},
    };
    const sigma = {
      on: (event: string, fn: (payload: Payload) => void) => fake.handlers.set(event, fn),
      removeListener: () => {},
      kill: () => {},
      resize: () => {},
      refresh: () => {},
      getSetting: (key: string) => fake.settings.get(key) ?? false,
      setSetting: (key: string, value: unknown) => fake.settings.set(key, value),
      getCamera: () => camera,
      getNodeDisplayData: () => ({ x: 0.5, y: 0.5, size: 4 }),
      getNodeState: () => ({ isHidden: false }),
      framedGraphToViewport: (p: { x: number; y: number }) => p,
      scaleSize: (size: number) => size,
      viewportToFramedGraph: (p: { x: number; y: number }) => p,
      viewportToGraph: (p: { x: number; y: number }) => ({ x: p.x * 2, y: p.y * 2 }),
      graphToViewport: (p: { x: number; y: number }) => p,
      getBBox: () => ({ x: [0, 1], y: [0, 1] }),
      getCustomBBox: () => null,
      setCustomBBox: () => {},
    };
    return {
      sigma,
      select: (id: string | null, emphasis?: Emphasis) => fake.selects.push({ id, emphasis }),
      placeLabels: () => {},
      // Each graph shown starts its own list of what it was told to select
      swap: () => void (fake.selects = []),
      lost: () => false,
      relabel: () => {},
      frame: () => {},
      natural: () => {},
      captionWidth: () => 0,
      drawSwapped: () => {},
      reink: () => {},
      cursor: (id: string | null, edge?: string | null) => {
        fake.cursors.push(id);
        fake.edgeCursors.push(edge ?? null);
      },
    };
  },
}));

// jsdom has no Worker: a worker layout runs until the test (or a drag) stops it
const runs = vi.hoisted(() => [] as { running: boolean; stop(): void }[]);
vi.mock("../../src/graph/layout.js", async (original) => {
  const real = await original<typeof import("../../src/graph/layout.js")>();
  const start = (onStop: () => void) => {
    const run = { running: true, stop: () => {} };
    runs.push(run);
    const stop = () => {
      if (!run.running) return;
      run.running = false;
      onStop();
    };
    run.stop = stop;
    return { isRunning: () => run.running, stop, reveal: () => {} };
  };
  return {
    ...real,
    startEngineLayout: (_graph: unknown, _preset: string, onStop: () => void) => start(onStop),
  };
});

beforeEach(() => {
  runs.length = 0;
  fake.handlers.clear();
  fake.selects = [];
  fake.settings.clear();
  fake.cursors = [];
  fake.edgeCursors = [];
});
afterEach(cleanup);

const pipers: GraphData = {
  nodes: [
    { id: "richard", labels: ["Person"], properties: { name: "Richard", age: 42 } },
    { id: "gavin", labels: ["Person"], properties: { name: "Gavin" } },
    { id: "pied-piper", labels: ["Company"], properties: { name: "Pied Piper" } },
  ],
  edges: [
    { id: "e1", type: "FOUNDED", source: "richard", target: "pied-piper", properties: {} },
    { id: "e2", type: "KNOWS", source: "gavin", target: "richard", properties: {} },
  ],
};

function ui(props: Partial<GraphViewProps>) {
  return (
    <ThemeProvider>
      <CategoryProvider>
        <GraphView nodes={pipers.nodes} edges={pipers.edges} layout="circular" {...props} />
      </CategoryProvider>
    </ThemeProvider>
  );
}

/** A Sigma pointer event at stage pixel (x, y); a touch when `touch` is set. */
function at(x: number, y: number, touch = false, button = 0, shiftKey = false) {
  const original = touch ? { touches: [{}], preventDefault: vi.fn() } : { button, shiftKey, preventDefault: vi.fn() };
  return { x, y, original, preventSigmaDefault: vi.fn() };
}

const fire = (name: string, payload: Payload) => act(() => fake.handlers.get(name)!(payload));

async function started(props: Partial<GraphViewProps>) {
  const view = render(ui(props));
  await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
  return view;
}

/** An app that holds both selections as the callbacks set them, as the Playground does. */
function Selecting({ log, props }: { log: { one: (string | null)[]; many: string[][] }; props?: Partial<GraphViewProps> }) {
  const [one, setOne] = useState<string | null>("richard");
  const [many, setMany] = useState<string[]>([]);
  return ui({
    selectedId: one,
    selectedIds: many,
    onSelect: (id) => {
      log.one.push(id);
      setOne(id);
    },
    onSelectMany: (ids) => {
      log.many.push(ids);
      setMany(ids);
    },
    ...props,
  });
}

/** A mouse event at (x, y) with these modifier keys. */
const keyed = (x: number, y: number, keys: { shiftKey?: boolean; ctrlKey?: boolean; metaKey?: boolean }) => ({
  x,
  y,
  original: { button: 0, shiftKey: false, ctrlKey: false, metaKey: false, ...keys, preventDefault: vi.fn() },
  preventSigmaDefault: vi.fn(),
});

describe("GraphView tools and note", () => {
  it("the tools are a float, and their box goes to the captions' obstacles with the legend's", async () => {
    const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      if (this.classList.contains("gu-graph-tools")) return new DOMRect(500, 12, 200, 34);
      return new DOMRect(0, 0, 0, 0);
    });
    try {
      await started({ tools: <button type="button">Find</button> });
      const tools = document.querySelector(".gu-graph-tools")!;
      expect(tools).toHaveClass("gu-float");
      expect(screen.getByRole("button", { name: "Find" }).closest(".gu-graph-tools")).toBe(tools);
      // Top of the stage, first in the Tab order: before the canvas, the legend and the zoom column
      for (const after of [".gu-graph-focus", ".gu-legend", ".gu-zoom"]) {
        expect(tools.compareDocumentPosition(document.querySelector(after)!) & Node.DOCUMENT_POSITION_FOLLOWING, after).toBeTruthy();
      }
      const user = userEvent.setup();
      await user.tab();
      expect(screen.getByRole("button", { name: "Find" })).toHaveFocus();
      await user.tab();
      expect(screen.getByRole("group", { name: "Graph canvas" })).toHaveFocus();
      await waitFor(() => expect(fake.live?.current.obstacles).toEqual([[500, 12, 700, 46]]));
    } finally {
      rect.mockRestore();
    }
  });

  it("the note is a polite status, in the page before it has text", async () => {
    const view = await started({});
    const status = document.querySelector(".gu-graph-note")!;
    expect(status).toHaveAttribute("role", "status");
    expect(status).toBeEmptyDOMElement();
    view.rerender(ui({ note: "Click a node to connect to." }));
    expect(document.querySelector(".gu-graph-note")).toBe(status);
    expect(status).toHaveTextContent("Click a node to connect to.");
    expect(document.querySelector(".gu-graph-tools")).toBeNull();
  });
});

describe("GraphView slots given false or an empty string", () => {
  for (const empty of [false, ""] as const) {
    it(`tools={${JSON.stringify(empty)}} and note={${JSON.stringify(empty)}} draw no float and no obstacle`, async () => {
      await started({ tools: empty, note: empty });
      expect(document.querySelector(".gu-graph-tools")).toBeNull();
      expect(document.querySelector(".gu-graph-note")).toBeEmptyDOMElement();
      await waitFor(() => expect(fake.live?.current.obstacles ?? []).toEqual([]));
    });
  }
});

describe("GraphView keyboard", () => {
  it("Tab reaches the canvas; arrows, Home and End move a cursor that is announced and drawn while focused", async () => {
    await started({});
    const user = userEvent.setup();
    const canvas = screen.getByRole("group", { name: "Graph canvas" });
    const status = screen.getByRole("status", { name: "Graph cursor" });
    await user.tab();
    expect(canvas).toHaveFocus();
    expect(status).toHaveTextContent("");
    // The first arrow starts on the first node, in the result order
    await user.keyboard("{ArrowRight}");
    expect(status).toHaveTextContent("Richard, Person, 1 of 3");
    expect(fake.cursors.at(-1)).toBe("richard");
    await user.keyboard("{End}");
    expect(status).toHaveTextContent("Pied Piper, Company, 3 of 3");
    await user.keyboard("{Home}");
    expect(status).toHaveTextContent("Richard, Person, 1 of 3");
    // Away from the canvas the cursor is neither drawn nor announced; back on it, it is again
    await user.tab();
    expect(fake.cursors.at(-1)).toBeNull();
    expect(status).toHaveTextContent("");
    await user.tab({ shift: true });
    expect(fake.cursors.at(-1)).toBe("richard");
    expect(status).toHaveTextContent("Richard, Person, 1 of 3");
    await user.keyboard("{Escape}");
    expect(status).toHaveTextContent("");
    expect(fake.cursors.at(-1)).toBeNull();
  });

  it("a press on the stage takes focus out of a text field, with no ring or cursor until a key the canvas takes; out of a button it leaves focus", async () => {
    await started({});
    const user = userEvent.setup();
    const canvas = screen.getByRole("group", { name: "Graph canvas" });
    const stage = document.querySelector<HTMLElement>(".gu-graph-stage")!;
    const status = screen.getByRole("status", { name: "Graph cursor" });
    const field = document.body.appendChild(document.createElement("textarea"));
    const button = document.body.appendChild(document.createElement("button"));
    try {
      // A cursor from before, then typing in a field beside the graph
      await user.tab();
      await user.keyboard("{ArrowRight}");
      expect(fake.cursors.at(-1)).toBe("richard");
      await user.type(field, "MATCH");
      expect(fake.cursors.at(-1)).toBeNull();
      // Pressed and released as a browser does: the press's mousedown keeps focus on the canvas
      await user.pointer({ keys: "[MouseLeft]", target: stage });
      expect(canvas).toHaveFocus();
      expect(canvas).toHaveAttribute("data-pointer");
      expect(fake.cursors.at(-1)).toBeNull();
      expect(status).toHaveTextContent("");
      // A key the canvas leaves (an app's own) types nothing and shows nothing; one it takes brings the ring and cursor
      await user.keyboard("s");
      expect(field).toHaveValue("MATCH");
      expect(canvas).toHaveAttribute("data-pointer");
      await user.keyboard("{ArrowRight}");
      expect(canvas).not.toHaveAttribute("data-pointer");
      expect(fake.cursors.at(-1)).not.toBeNull();
      // Out of a button the press leaves focus alone, and the browser's own mousedown handling with it
      act(() => button.focus());
      fireEvent.pointerDown(stage);
      expect(button).toHaveFocus();
      expect(fireEvent.mouseDown(stage)).toBe(true);
    } finally {
      field.remove();
      button.remove();
    }
  });

  it("starts on the selected node, and Enter, the menu key and Shift+F10 act on the cursor node", async () => {
    const onSelect = vi.fn();
    const onContextMenu = vi.fn();
    await started({ selectedId: "gavin", onSelect, onContextMenu });
    const user = userEvent.setup();
    await user.tab();
    await user.keyboard("{ArrowDown}");
    expect(screen.getByRole("status", { name: "Graph cursor" })).toHaveTextContent("Gavin, Person, 2 of 3");
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledWith("gavin");
    await user.keyboard("{ContextMenu}");
    await user.keyboard("{Shift>}{F10}{/Shift}");
    expect(onContextMenu).toHaveBeenCalledTimes(2);
    // In window pixels: the stage's box (at 0, 0 in jsdom) plus the node's viewport point
    expect(onContextMenu).toHaveBeenLastCalledWith({ kind: "node", id: "gavin" }, expect.objectContaining({ x: expect.any(Number), y: expect.any(Number) }));
  });

  it("describes its keys to assistive technology, as a graph; the menu key only with a menu", async () => {
    const view = await started({ onContextMenu: () => {} });
    const canvas = screen.getByRole("group", { name: "Graph canvas" });
    expect(canvas).toHaveAttribute("aria-roledescription", "graph");
    expect(canvas).toHaveAccessibleDescription(
      "Arrow keys move between nodes. Home and End go to the first and last node. R and Shift+R step through the node's relationships. Enter selects the node or relationship. Shift+F10 opens its menu. Escape goes back to the node, then clears the cursor.",
    );
    // The list is the description only: out of the reading order
    expect(document.getElementById(canvas.getAttribute("aria-describedby")!)).not.toBeVisible();
    view.rerender(ui({}));
    expect(canvas).toHaveAccessibleDescription(
      "Arrow keys move between nodes. Home and End go to the first and last node. R and Shift+R step through the node's relationships. Enter selects the node or relationship. Escape goes back to the node, then clears the cursor.",
    );
  });

  it("leaves keys with Alt, Control or Meta to the browser and the app", async () => {
    await started({});
    const user = userEvent.setup();
    await user.tab();
    const canvas = screen.getByRole("group", { name: "Graph canvas" });
    const status = screen.getByRole("status", { name: "Graph cursor" });
    for (const key of ["{Control>}{Home}{/Control}", "{Alt>}{ArrowLeft}{/Alt}", "{Meta>}{ArrowRight}{/Meta}"]) {
      await user.keyboard(key);
      expect(status).toHaveTextContent("");
    }
    // Not taken: nothing prevents the browser's own handling
    const event = new KeyboardEvent("keydown", { key: "ArrowLeft", altKey: true, bubbles: true, cancelable: true });
    canvas.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it("skips hidden nodes, and without a cursor Enter and Escape do nothing", async () => {
    const onSelect = vi.fn();
    await started({ hiddenCategories: ["Company"], onSelect });
    const user = userEvent.setup();
    await user.tab();
    await user.keyboard("{Enter}{Escape}");
    expect(onSelect).not.toHaveBeenCalled();
    await user.keyboard("{End}");
    expect(screen.getByRole("status", { name: "Graph cursor" })).toHaveTextContent("Gavin, Person, 2 of 2");
  });

  it("Enter finishes a connect under way instead of selecting", async () => {
    const onSelect = vi.fn();
    const onConnect = vi.fn();
    await started({ connectFrom: "richard", onSelect, onConnect });
    const user = userEvent.setup();
    await user.tab();
    await user.keyboard("{End}{Enter}");
    expect(onConnect).toHaveBeenCalledWith("richard", "pied-piper");
    expect(onSelect).not.toHaveBeenCalled();
  });
});

describe("GraphView relationships", () => {
  it("a click or a tap on a relationship selects it through onSelect, as a node is; edges report events for it", async () => {
    const onSelect = vi.fn();
    await started({ onSelect });
    expect(fake.settings.get("enableEdgeEvents")).toBe(true);
    fire("clickEdge", { edge: "e1", event: at(5, 5) });
    expect(onSelect).toHaveBeenLastCalledWith("e1");
    expect(fake.selects.at(-1)?.id).toBe("e1");
    fire("clickEdge", { edge: "e2", event: at(5, 5, true) });
    expect(onSelect).toHaveBeenLastCalledWith("e2");
  });

  it("without onSelect a relationship click selects nothing, and edges report no events", async () => {
    await started({});
    expect(fake.settings.has("enableEdgeEvents")).toBe(false);
  });

  it("the hit area around a hairline is about 27px (13px each side) for every pointer", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: false, media: query, addEventListener: () => {}, removeEventListener: () => {} }));
    try {
      await started({ onSelect: () => {} });
      expect(fake.settings.get("edgePickingPadding")).toBe(26);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("with onSelect alone, a graph above the cap picks no relationships; a menu or a double click picks at any size", () => {
    expect(EDGE_PICKING_MAX).toBe(3000);
    const select = { onSelect: () => {} };
    expect(picksEdges(select, EDGE_PICKING_MAX)).toBe(true);
    expect(picksEdges(select, EDGE_PICKING_MAX + 1)).toBe(false);
    expect(picksEdges({ ...select, onContextMenu: () => {} }, 25_000)).toBe(true);
    expect(picksEdges({ onDoubleClick: () => {} }, 25_000)).toBe(true);
    expect(picksEdges({}, 10)).toBe(false);
  });

  it("a relationship click while a connect is under way, or as a box drag's lift, does not select", async () => {
    const onSelect = vi.fn();
    await started({ onSelect, connectFrom: "richard" });
    fire("clickEdge", { edge: "e1", event: at(5, 5) });
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("Shift+click adds a node to the selection or takes it out; the single selected node joins it and can leave again", async () => {
    const log = { one: [] as (string | null)[], many: [] as string[][] };
    render(<Selecting log={log} />);
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    fire("clickNode", { node: "gavin", event: at(5, 5, false, 0, true) });
    expect(log.many.at(-1)).toEqual(["richard", "gavin"]);
    // The single selection is handed over to the set
    expect(log.one).toEqual([null]);
    fire("clickNode", { node: "richard", event: at(5, 5, false, 0, true) });
    expect(log.many.at(-1)).toEqual(["gavin"]);
    expect(fake.selects.at(-1)).toMatchObject({ id: null });
    expect([...(fake.selects.at(-1)?.emphasis?.many ?? [])]).toEqual(["gavin"]);
  });

  it("without onSelectMany, Shift+click selects the one node; Shift+click on a relationship does nothing", async () => {
    const onSelect = vi.fn();
    const onSelectMany = vi.fn();
    const view = await started({ onSelect });
    fire("clickNode", { node: "gavin", event: at(5, 5, false, 0, true) });
    expect(onSelect).toHaveBeenLastCalledWith("gavin");
    view.rerender(ui({ onSelect, onSelectMany, selectedIds: ["gavin"] }));
    onSelect.mockClear();
    fire("clickEdge", { edge: "e1", event: at(5, 5, false, 0, true) });
    expect(onSelect).not.toHaveBeenCalled();
    expect(onSelectMany).not.toHaveBeenCalled();
  });

  it("Shift+Enter on the cursor node adds it to the selection or takes it out, and the canvas says so", async () => {
    const onSelectMany = vi.fn();
    await started({ onSelectMany, selectedIds: [] });
    const user = userEvent.setup();
    await user.tab();
    await user.keyboard("{Home}{Shift>}{Enter}{/Shift}");
    expect(onSelectMany).toHaveBeenLastCalledWith(["richard"], "click", []);
    expect(screen.getByRole("group", { name: "Graph canvas" })).toHaveAccessibleDescription(
      expect.stringContaining("Shift+Enter adds the node to the selection or takes it out."),
    );
  });

  it("R steps the cursor from a node to its relationships, read with both ends; Shift+R steps back; Escape goes back to the node", async () => {
    const onSelect = vi.fn();
    const onContextMenu = vi.fn();
    await started({ onSelect, onContextMenu });
    const user = userEvent.setup();
    const status = screen.getByRole("status", { name: "Graph cursor" });
    await user.tab();
    await user.keyboard("{Home}");
    expect(status).toHaveTextContent("Richard, Person, 1 of 3");
    await user.keyboard("r");
    expect(status).toHaveTextContent("FOUNDED, Richard to Pied Piper, relationship 1 of 2");
    expect(fake.cursors.at(-1)).toBe("richard");
    expect(fake.edgeCursors.at(-1)).toBe("e1");
    await user.keyboard("r");
    expect(status).toHaveTextContent("KNOWS, Gavin to Richard, relationship 2 of 2");
    // Past the last it wraps; Shift+R goes the other way
    await user.keyboard("r");
    expect(status).toHaveTextContent("FOUNDED, Richard to Pied Piper, relationship 1 of 2");
    await user.keyboard("{Shift>}R{/Shift}");
    expect(status).toHaveTextContent("KNOWS, Gavin to Richard, relationship 2 of 2");
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenLastCalledWith("e2");
    await user.keyboard("{Shift>}{F10}{/Shift}");
    expect(onContextMenu).toHaveBeenLastCalledWith({ kind: "edge", id: "e2" }, expect.objectContaining({ x: expect.any(Number), y: expect.any(Number) }));
    await user.keyboard("{Escape}");
    expect(status).toHaveTextContent("Richard, Person, 1 of 3");
    expect(fake.edgeCursors.at(-1)).toBeNull();
    await user.keyboard("{Escape}");
    expect(status).toHaveTextContent("");
  });

  it("an arrow from a relationship moves on from its node; one to a hidden node is skipped; a node without any stays", async () => {
    const view = await started({ hiddenCategories: ["Company"] });
    const user = userEvent.setup();
    const status = screen.getByRole("status", { name: "Graph cursor" });
    await user.tab();
    await user.keyboard("{Home}r");
    // FOUNDED goes to the hidden Pied Piper: only KNOWS is left
    expect(status).toHaveTextContent("KNOWS, Gavin to Richard, relationship 1 of 1");
    await user.keyboard("{End}");
    expect(status).toHaveTextContent("Gavin, Person, 2 of 2");
    expect(fake.edgeCursors.at(-1)).toBeNull();
    view.rerender(ui({}));
    const lone: GraphData = { ...pipers, nodes: [...pipers.nodes, { id: "jared", labels: ["Person"], properties: { name: "Jared" } }] };
    view.rerender(ui({ ...lone }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    screen.getByRole("group", { name: "Graph canvas" }).focus();
    await user.keyboard("{End}r");
    expect(status).toHaveTextContent("Jared has no relationships shown.");
  });

  it("R before the cursor starts it on the first node's relationships; on a node with none shown, the status says so", async () => {
    const view = await started({});
    const user = userEvent.setup();
    const status = screen.getByRole("status", { name: "Graph cursor" });
    await user.tab();
    await user.keyboard("r");
    expect(status).toHaveTextContent("FOUNDED, Richard to Pied Piper, relationship 1 of 2");
    // With the people hidden, Pied Piper's one relationship goes to a hidden node
    view.rerender(ui({ hiddenCategories: ["Person"] }));
    await user.keyboard("{Home}r");
    expect(status).toHaveTextContent("Pied Piper has no relationships shown.");
    await user.keyboard("{End}");
    expect(status).toHaveTextContent("Pied Piper, Company, 1 of 1");
  });

  it("the canvas describes the relationship keys", async () => {
    await started({});
    expect(screen.getByRole("group", { name: "Graph canvas" })).toHaveAccessibleDescription(
      "Arrow keys move between nodes. Home and End go to the first and last node. R and Shift+R step through the node's relationships. Enter selects the node or relationship. Escape goes back to the node, then clears the cursor.",
    );
  });
});

describe("GraphView Ctrl and Cmd+click", () => {
  afterEach(() => vi.restoreAllMocks());
  const ready = () => waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));

  it("on Windows and Linux, Ctrl+click adds a node to the selection and Meta+click selects one node", async () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("Win32");
    const log = { one: [] as (string | null)[], many: [] as string[][] };
    render(<Selecting log={log} />);
    await ready();
    fire("clickNode", { node: "gavin", event: keyed(5, 5, { ctrlKey: true }) });
    expect(log.many.at(-1)).toEqual(["richard", "gavin"]);
    fire("clickNode", { node: "pied-piper", event: keyed(5, 5, { metaKey: true }) });
    expect(log.one.at(-1)).toBe("pied-piper");
  });

  it("on macOS, Cmd+click adds; Ctrl+click adds nothing and still opens the context menu", async () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    const onContextMenu = vi.fn();
    const log = { one: [] as (string | null)[], many: [] as string[][] };
    render(<Selecting log={log} props={{ onContextMenu }} />);
    await ready();
    fire("clickNode", { node: "gavin", event: keyed(5, 5, { metaKey: true }) });
    expect(log.many.at(-1)).toEqual(["richard", "gavin"]);
    const many = log.many.length;
    fire("rightClickNode", { node: "pied-piper", event: keyed(5, 5, { ctrlKey: true }) });
    expect(onContextMenu).toHaveBeenLastCalledWith({ kind: "node", id: "pied-piper" }, expect.anything());
    fire("clickNode", { node: "pied-piper", event: keyed(5, 5, { ctrlKey: true }) });
    expect(log.many).toHaveLength(many);
    expect(log.one.at(-1)).toBe("pied-piper");
  });

  it("Ctrl+click on a relationship (not macOS) does nothing, so the selection stays", async () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("Linux x86_64");
    const onSelect = vi.fn();
    await started({ onSelect, onSelectMany: () => {}, selectedIds: ["gavin"] });
    fire("clickEdge", { edge: "e1", event: keyed(5, 5, { ctrlKey: true }) });
    expect(onSelect).not.toHaveBeenCalled();
  });
});

describe("GraphView multi-selection relationships", () => {
  const boxAll = () => {
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
  };

  it("a box reports the relationships among its nodes, by id", async () => {
    const onSelectMany = vi.fn();
    await started({ onSelectMany, selectionMode: "box" });
    boxAll();
    expect(onSelectMany.mock.lastCall![2]).toEqual(["e1", "e2"]);
  });

  it("a hidden relationship is left out; a faded one is in", async () => {
    const onSelectMany = vi.fn();
    const view = await started({ onSelectMany, selectionMode: "box", shown: { edges: new Set(["e1"]), outside: "hide" } });
    boxAll();
    expect(onSelectMany.mock.lastCall![2]).toEqual(["e1"]);
    view.rerender(ui({ onSelectMany, selectionMode: "box", shown: { edges: new Set(["e1"]), outside: "fade" } }));
    boxAll();
    expect(onSelectMany.mock.lastCall![2]).toEqual(["e1", "e2"]);
    view.rerender(ui({ onSelectMany, selectionMode: "box", hiddenCategories: ["Company"] }));
    boxAll();
    expect(onSelectMany.mock.lastCall![2]).toEqual(["e2"]);
  });

  it("nodes picked one by one report the relationships between them; one with an end out is left out", async () => {
    const onSelectMany = vi.fn();
    await started({ onSelectMany, selectedId: "richard", selectedIds: [] });
    fire("clickNode", { node: "gavin", event: at(5, 5, false, 0, true) });
    expect(onSelectMany).toHaveBeenLastCalledWith(["richard", "gavin"], "click", ["e2"]);
  });

  // The app's edges, not the view's generated keys
  it("an app's relationships without an id are reported by their ends, a parallel pair once per edge", async () => {
    const onSelectMany = vi.fn();
    const edges = [
      { source: "gavin", target: "richard" },
      { source: "gavin", target: "richard" },
      { id: "e1", source: "richard", target: "pied-piper" },
    ];
    await started({ onSelectMany, selectionMode: "box", edges });
    boxAll();
    expect(onSelectMany.mock.lastCall![2]).toEqual([["gavin", "richard"], ["gavin", "richard"], "e1"]);
  });
});

describe("GraphView box select toggle", () => {
  it("shows only for a view that takes a box selection", async () => {
    await started({});
    expect(screen.queryByRole("button", { name: "Box select" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Lasso select" })).toBeNull();
  });

  it("is a toggle named Box select that switches the mode, by click, Enter and Space", async () => {
    const user = userEvent.setup();
    const onSelectionModeChange = vi.fn();
    await started({ onSelectMany: () => {}, onSelectionModeChange });
    const toggle = screen.getByRole("button", { name: "Box select" });
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    await user.click(toggle);
    expect(onSelectionModeChange).toHaveBeenLastCalledWith("box");
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    toggle.focus();
    await user.keyboard("{Enter}");
    expect(onSelectionModeChange).toHaveBeenLastCalledWith("click");
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    await user.keyboard(" ");
    expect(toggle).toHaveAttribute("aria-pressed", "true");
  });

  it("reflects a controlled selectionMode", async () => {
    const view = await started({ onSelectMany: () => {}, selectionMode: "box" });
    expect(screen.getByRole("button", { name: "Box select" })).toHaveAttribute("aria-pressed", "true");
    view.rerender(ui({ onSelectMany: () => {}, selectionMode: "click" }));
    expect(screen.getByRole("button", { name: "Box select" })).toHaveAttribute("aria-pressed", "false");
  });
});

describe("GraphView lasso select", () => {
  const polygon = () => document.querySelector<SVGPolygonElement>(".gu-graph-lasso polygon")!;
  const square = () => {
    fire("downStage", { event: at(-1000, -1000) });
    for (const [x, y] of [
      [1000, -1000],
      [1000, 1000],
      [-1000, 1000],
    ])
      fire("moveBody", { event: at(x, y) });
  };

  it("is a toggle named Lasso select after Box select in the Tab order; one pressed releases the other", async () => {
    const user = userEvent.setup();
    const onSelectionModeChange = vi.fn();
    await started({ onSelectMany: () => {}, onSelectionModeChange });
    const box = screen.getByRole("button", { name: "Box select" });
    const lasso = screen.getByRole("button", { name: "Lasso select" });
    expect(lasso).toHaveAttribute("aria-pressed", "false");
    box.focus();
    await user.tab();
    expect(lasso).toHaveFocus();
    await user.keyboard(" ");
    expect(onSelectionModeChange).toHaveBeenLastCalledWith("lasso");
    expect(lasso).toHaveAttribute("aria-pressed", "true");
    expect(box).toHaveAttribute("aria-pressed", "false");
    await user.click(box);
    expect(onSelectionModeChange).toHaveBeenLastCalledWith("box");
    expect(lasso).toHaveAttribute("aria-pressed", "false");
    await user.click(box);
    expect(onSelectionModeChange).toHaveBeenLastCalledWith("click");
  });

  it("reflects a controlled selectionMode of lasso", async () => {
    await started({ onSelectMany: () => {}, selectionMode: "lasso" });
    expect(screen.getByRole("button", { name: "Lasso select" })).toHaveAttribute("aria-pressed", "true");
  });

  it("a drag draws the path and selects the nodes inside it, by lasso, with their relationships", async () => {
    const onSelectMany = vi.fn();
    await started({ onSelectMany, selectionMode: "lasso" });
    square();
    expect(polygon()).toHaveAttribute("data-on");
    expect(polygon().getAttribute("points")).toBe("-1000,-1000 1000,-1000 1000,1000 -1000,1000");
    fire("upStage", { event: at(-1000, 1000) });
    expect(polygon()).not.toHaveAttribute("data-on");
    expect(onSelectMany).toHaveBeenCalledTimes(1);
    expect(onSelectMany.mock.calls[0][0].sort()).toEqual(["gavin", "pied-piper", "richard"]);
    expect(onSelectMany.mock.calls[0].slice(1)).toEqual(["lasso", ["e1", "e2"]]);
  });

  it("Escape cancels a lasso under way: no path, no selection, no pan, and the lift keeps the selection", async () => {
    const onSelectMany = vi.fn();
    const onSelect = vi.fn();
    await started({ onSelectMany, onSelect, selectionMode: "lasso" });
    square();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(polygon()).not.toHaveAttribute("data-on");
    const move = at(-900, 900);
    fire("moveBody", { event: move });
    expect(move.preventSigmaDefault).toHaveBeenCalled();
    fire("upStage", { event: at(-900, 900) });
    fire("clickStage", { event: at(-900, 900) });
    expect(onSelectMany).not.toHaveBeenCalled();
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("Escape without a lasso under way is left to the canvas and the app", async () => {
    await started({ onSelectMany: () => {}, selectionMode: "lasso" });
    const event = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    window.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  // The lift of a short lasso is not a clear
  it("the stage click that ends a short lasso drag keeps the lasso selection", async () => {
    const onSelect = vi.fn();
    await started({ onSelectMany: () => {}, onSelect, selectionMode: "lasso" });
    square();
    fire("upStage", { event: at(-1000, 1000) });
    fire("clickStage", { event: at(-1000, 1000) });
    expect([...(fake.selects.at(-1)?.emphasis?.many ?? [])].sort()).toEqual(["gavin", "pied-piper", "richard"]);
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("a lasso cut off by the renderer's end leaves no path drawn", async () => {
    await started({ onSelectMany: () => {}, selectionMode: "lasso" });
    square();
    fire("kill", {});
    expect(polygon()).not.toHaveAttribute("data-on");
  });

  it("records a point every 4 px: a slow 100 px drag keeps 26", async () => {
    await started({ onSelectMany: () => {}, selectionMode: "lasso" });
    fire("downStage", { event: at(0, 0) });
    for (let x = 1; x <= 100; x++) fire("moveBody", { event: at(x, 0) });
    expect(polygon().getAttribute("points")!.split(" ")).toHaveLength(26);
  });

  it("in lasso mode a click still selects one node and Shift+click adds it (the single-pointer way)", async () => {
    const log = { one: [] as (string | null)[], many: [] as string[][] };
    render(<Selecting log={log} props={{ selectionMode: "lasso" }} />);
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    fire("clickNode", { node: "gavin", event: at(5, 5) });
    expect(log.one.at(-1)).toBe("gavin");
    fire("clickNode", { node: "pied-piper", event: at(5, 5, false, 0, true) });
    expect(log.many.at(-1)).toEqual(["gavin", "pied-piper"]);
  });

  it("Shift+click added to a lasso selection keeps reporting lasso", async () => {
    const onSelectMany = vi.fn();
    await started({ onSelectMany, selectionMode: "lasso", edges: [pipers.edges[0]] });
    square();
    fire("upStage", { event: at(-1000, 1000) });
    fire("clickNode", { node: "gavin", event: at(5, 5, false, 0, true) });
    expect(onSelectMany.mock.lastCall![1]).toBe("lasso");
  });
});

describe("GraphView search", () => {
  // "d" matches Richard and Pied Piper, not Gavin
  it("onHighlightMatches gets the matches in the order of nodes, once each, without hidden ones, when they change", async () => {
    const onHighlightMatches = vi.fn();
    const view = await started({ highlight: "d", onHighlightMatches });
    expect(onHighlightMatches).toHaveBeenLastCalledWith(["richard", "pied-piper"]);
    const calls = onHighlightMatches.mock.calls.length;
    view.rerender(ui({ highlight: "D", onHighlightMatches }));
    expect(onHighlightMatches).toHaveBeenCalledTimes(calls);
    view.rerender(ui({ nodes: [...pipers.nodes].reverse(), highlight: "d", onHighlightMatches }));
    await waitFor(() => expect(onHighlightMatches).toHaveBeenLastCalledWith(["pied-piper", "richard"]));
    view.rerender(ui({ nodes: [...pipers.nodes, pipers.nodes[0]], highlight: "d", onHighlightMatches }));
    await waitFor(() => expect(onHighlightMatches).toHaveBeenLastCalledWith(["richard", "pied-piper"]));
    view.rerender(ui({ highlight: "d", hiddenCategories: ["Company"], onHighlightMatches }));
    await waitFor(() => expect(onHighlightMatches).toHaveBeenLastCalledWith(["richard"]));
    // Every match hidden
    view.rerender(ui({ highlight: "gav", hiddenCategories: ["Person"], onHighlightMatches }));
    await waitFor(() => expect(onHighlightMatches).toHaveBeenLastCalledWith([]));
    view.rerender(ui({ highlight: "", onHighlightMatches }));
    expect(onHighlightMatches).toHaveBeenLastCalledWith([]);
  });

  it("says the centred match in the polite status, wrapping an index past either end", async () => {
    const view = await started({ highlight: "d", highlightIndex: 1 });
    const note = document.querySelector(".gu-graph-note")!;
    expect(note).toHaveTextContent("Pied Piper, 2 of 2");
    view.rerender(ui({ highlight: "d", highlightIndex: 2 }));
    expect(note).toHaveTextContent("Richard, 1 of 2");
    view.rerender(ui({ highlight: "d", highlightIndex: -1 }));
    expect(note).toHaveTextContent("Pied Piper, 2 of 2");
    for (const props of [{ highlight: "d" }, { highlight: "zzz", highlightIndex: 0 }, { highlight: "d", highlightIndex: Number.NaN }]) {
      view.rerender(ui(props));
      expect(note).toBeEmptyDOMElement();
    }
  });

  it("notes.highlightMatch words the announcement", async () => {
    await started({ highlight: "d", highlightIndex: 0, notes: { highlightMatch: (name, at, of) => `${name} (${at}/${of})` } });
    expect(document.querySelector(".gu-graph-note")).toHaveTextContent("Richard (1/2)");
  });
});

describe("GraphView gestures", () => {
  it("a right-click reports its target and the point in window pixels, and keeps the browser menu shut", async () => {
    const onContextMenu = vi.fn();
    await started({ onContextMenu });
    const stage = document.querySelector(".gu-graph-stage")!;
    vi.spyOn(stage, "getBoundingClientRect").mockReturnValue({ left: 100, top: 50 } as DOMRect);
    const event = at(10, 20);
    fire("rightClickNode", { node: "richard", event });
    expect(onContextMenu).toHaveBeenLastCalledWith({ kind: "node", id: "richard" }, { x: 110, y: 70 });
    expect(event.original.preventDefault).toHaveBeenCalled();
    fire("rightClickEdge", { edge: "e1", event: at(1, 2) });
    expect(onContextMenu).toHaveBeenLastCalledWith({ kind: "edge", id: "e1" }, { x: 101, y: 52 });
    fire("rightClickStage", { event: at(3, 4) });
    expect(onContextMenu).toHaveBeenLastCalledWith({ kind: "stage", graph: { x: 6, y: 8 } }, { x: 103, y: 54 });
    // Edges report events only for a view that asks for them
    expect(fake.settings.get("enableEdgeEvents")).toBe(true);
  });

  it("edge events follow the handlers, also when they arrive after the renderer started", async () => {
    const view = await started({});
    expect(fake.settings.has("enableEdgeEvents")).toBe(false);
    const onContextMenu = vi.fn();
    view.rerender(ui({ onContextMenu }));
    await waitFor(() => expect(fake.settings.get("enableEdgeEvents")).toBe(true));
    fire("rightClickEdge", { edge: "e2", event: at(0, 0) });
    expect(onContextMenu).toHaveBeenCalledWith({ kind: "edge", id: "e2" }, expect.any(Object));
    view.rerender(ui({}));
    await waitFor(() => expect(fake.settings.get("enableEdgeEvents")).toBe(false));
  });

  it("a double click reports its target", async () => {
    const onDoubleClick = vi.fn();
    await started({ onDoubleClick });
    const event = at(0, 0);
    fire("doubleClickNode", { node: "gavin", event });
    expect(onDoubleClick).toHaveBeenCalledWith({ kind: "node", id: "gavin" });
    // A node's double click does not zoom the camera too
    expect(event.preventSigmaDefault).toHaveBeenCalled();
  });

  it("a touch long press opens the context menu, and the click that ends it does not select", async () => {
    const onContextMenu = vi.fn();
    const onSelect = vi.fn();
    await started({ onContextMenu, onSelect });
    fire("downNode", { node: "richard", event: at(5, 5, true) });
    await new Promise((r) => setTimeout(r, 550));
    expect(onContextMenu).toHaveBeenCalledWith({ kind: "node", id: "richard" }, expect.any(Object));
    fire("upNode", { node: "richard", event: at(5, 5, true) });
    fire("clickNode", { node: "richard" });
    expect(onSelect).not.toHaveBeenCalled();
    // After the ignore window a click selects again
    await new Promise((r) => setTimeout(r, 450));
    fire("clickNode", { node: "richard" });
    expect(onSelect).toHaveBeenCalledWith("richard");
  });

  it("a short touch or one that moves is no long press", async () => {
    const onContextMenu = vi.fn();
    await started({ onContextMenu });
    fire("downNode", { node: "richard", event: at(5, 5, true) });
    fire("upNode", { node: "richard", event: at(5, 5, true) });
    fire("downStage", { event: at(5, 5, true) });
    fire("moveBody", { event: at(40, 5, true) });
    await new Promise((r) => setTimeout(r, 550));
    expect(onContextMenu).not.toHaveBeenCalled();
  });

  it("a node pressed with a few pixels of jitter is no drag: nothing is pinned and the layout keeps running", async () => {
    const onPin = vi.fn();
    render(ui({ onPin, layout: "classic" }));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "running"));
    // Sigma starts its drag session on the first move after a down on a node, however small
    fire("downNode", { node: "richard", event: at(50, 50) });
    fire("nodeDragStart", { node: "richard", event: at(51, 51) });
    fire("moveBody", { event: at(52, 51) });
    fire("nodeDragEnd", { node: "richard", event: at(52, 51) });
    fire("upNode", { node: "richard", event: at(52, 51) });
    expect(onPin).not.toHaveBeenCalled();
    expect(runs[0].running).toBe(true);
    expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "running");

    // A real drag stops the layout once it is past the tolerance, and pins on the drop
    fire("downNode", { node: "richard", event: at(50, 50) });
    fire("nodeDragStart", { node: "richard", event: at(51, 50) });
    fire("moveBody", { event: at(51, 50) });
    expect(runs[0].running).toBe(true);
    fire("moveBody", { event: at(90, 50) });
    expect(runs[0].running).toBe(false);
    fire("nodeDragEnd", { node: "richard", event: at(90, 50) });
    fire("upNode", { node: "richard", event: at(90, 50) });
    expect(onPin).toHaveBeenCalledWith("richard");
    expect(onPin.mock.calls[0]).toHaveLength(1);
  });

  it("a right-button drag pins nothing", async () => {
    const onPin = vi.fn();
    await started({ onPin });
    fire("downNode", { node: "richard", event: at(50, 50, false, 2) });
    fire("nodeDragStart", { node: "richard", event: at(51, 50, false, 2), preventSigmaDefault: vi.fn() });
    fire("moveBody", { event: at(90, 50, false, 2) });
    fire("nodeDragEnd", { node: "richard", event: at(90, 50, false, 2) });
    fire("upNode", { node: "richard", event: at(90, 50, false, 2) });
    expect(onPin).not.toHaveBeenCalled();
  });

  it("a touch long press on a node survives a few pixels of jitter, which starts Sigma's drag", async () => {
    const onContextMenu = vi.fn();
    await started({ onContextMenu });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      fire("downNode", { node: "richard", event: at(50, 50, true) });
      fire("nodeDragStart", { node: "richard", event: at(52, 51, true) });
      fire("moveBody", { event: at(53, 51, true) });
      act(() => void vi.advanceTimersByTime(500));
      expect(onContextMenu).toHaveBeenCalledWith({ kind: "node", id: "richard" }, expect.any(Object));
    } finally {
      vi.useRealTimers();
    }
  });

  it("while connectFrom is set a click on another node connects, and Escape cancels", async () => {
    const onConnect = vi.fn();
    const onConnectCancel = vi.fn();
    const onSelect = vi.fn();
    const view = await started({ connectFrom: "richard", onConnect, onConnectCancel, onSelect });
    expect(document.querySelector(".gu-graph-connect")).not.toBeNull();
    fire("clickNode", { node: "gavin" });
    expect(onConnect).toHaveBeenCalledWith("richard", "gavin");
    expect(onSelect).not.toHaveBeenCalled();
    expect(onConnectCancel).not.toHaveBeenCalled();

    view.rerender(ui({ connectFrom: "gavin", onConnect, onConnectCancel, onSelect }));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onConnectCancel).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".gu-graph-connect")).toBeNull();
    fire("clickNode", { node: "richard" });
    expect(onConnect).toHaveBeenCalledTimes(1);
    expect(onSelect).toHaveBeenCalledWith("richard");
  });

  it("the Escape that cancels a connect is marked handled; one without a connect is not", async () => {
    const onConnectCancel = vi.fn();
    const view = await started({ connectFrom: "richard", onConnectCancel });
    const escape = () => new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
    const first = escape();
    window.dispatchEvent(first);
    expect(onConnectCancel).toHaveBeenCalledTimes(1);
    expect(first.defaultPrevented).toBe(true);
    view.rerender(ui({ connectFrom: null, onConnectCancel }));
    const second = escape();
    window.dispatchEvent(second);
    expect(second.defaultPrevented).toBe(false);
  });

  it("an app's bubble-phase Escape listener, added first, sees a connect cancel as handled", async () => {
    const seen: boolean[] = [];
    const app = (e: KeyboardEvent) => seen.push(e.defaultPrevented);
    window.addEventListener("keydown", app);
    try {
      const view = await started({ connectFrom: "richard", onConnectCancel: vi.fn() });
      const escape = () => new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
      document.body.dispatchEvent(escape());
      view.rerender(ui({ connectFrom: null }));
      document.body.dispatchEvent(escape());
      expect(seen).toEqual([true, false]);
    } finally {
      window.removeEventListener("keydown", app);
    }
  });

  it("an Escape typed in a field, a menu or a dialog, or already handled, leaves the connect running", async () => {
    const onConnectCancel = vi.fn();
    await started({ connectFrom: "richard", onConnectCancel });
    const field = document.body.appendChild(document.createElement("input"));
    const menu = document.body.appendChild(document.createElement("div"));
    menu.setAttribute("role", "menu");
    const item = menu.appendChild(document.createElement("button"));
    const dialog = document.body.appendChild(document.createElement("dialog"));
    const inDialog = dialog.appendChild(document.createElement("button"));
    try {
      for (const target of [field, item, inDialog]) {
        const e = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
        target.dispatchEvent(e);
        expect(e.defaultPrevented).toBe(false);
      }
      const handled = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
      handled.preventDefault();
      document.body.dispatchEvent(handled);
      expect(onConnectCancel).not.toHaveBeenCalled();
      expect(document.querySelector(".gu-graph-connect")).not.toBeNull();
      fireEvent.keyDown(document.body, { key: "Escape" });
      expect(onConnectCancel).toHaveBeenCalledOnce();
    } finally {
      field.remove();
      menu.remove();
      dialog.remove();
    }
  });

  it("the connect hairline follows the camera: a pan or zoom redraws it from the node to the pointer", async () => {
    await started({ connectFrom: "richard" });
    fire("moveBody", { event: at(40, 30) });
    const line = document.querySelector(".gu-graph-connect line")!;
    expect(line.getAttribute("x2")).toBe("40");
    line.setAttribute("x1", "stale");
    act(() => fake.handlers.get("camera:updated")!({}));
    expect(line.getAttribute("x1")).not.toBe("stale");
    expect(line.getAttribute("x2")).toBe("40");
  });

  it("a right-button press on a node never drags it", async () => {
    await started({});
    const cancel = vi.fn();
    fire("downNode", { node: "gavin", event: at(0, 0, false, 2) });
    fire("nodeDragStart", { node: "gavin", event: at(1, 0, false, 2), preventSigmaDefault: cancel });
    expect(cancel).toHaveBeenCalled();
    const left = vi.fn();
    fire("downNode", { node: "gavin", event: at(0, 0) });
    fire("nodeDragStart", { node: "gavin", event: at(1, 0), preventSigmaDefault: left });
    expect(left).not.toHaveBeenCalled();
  });

  it("a press on a node on the lower layer never drags it", async () => {
    let graph: MultiDirectedGraph | undefined;
    await started({ onReady: (api: { graph: MultiDirectedGraph } | null) => void (api && (graph = api.graph)) });
    graph!.setNodeAttribute("gavin", "background", true);
    const cancel = vi.fn();
    fire("downNode", { node: "gavin", event: at(0, 0) });
    fire("nodeDragStart", { node: "gavin", event: at(1, 0), preventSigmaDefault: cancel });
    expect(cancel).toHaveBeenCalled();
  });

  it("a box drag cut off by the renderer's end leaves no box drawn", async () => {
    await started({ onSelectMany: () => {}, selectionMode: "box" });
    fire("downStage", { event: at(0, 0) });
    fire("moveBody", { event: at(50, 50) });
    const box = document.querySelector<HTMLElement>(".gu-graph-box")!;
    expect(box).toHaveAttribute("data-on");
    fire("kill", {});
    expect(box).not.toHaveAttribute("data-on");
  });

  it("a stage click cancels a connect without connecting", async () => {
    const onConnect = vi.fn();
    const onConnectCancel = vi.fn();
    await started({ connectFrom: "richard", onConnect, onConnectCancel });
    fire("clickStage", { event: at(0, 0) });
    expect(onConnectCancel).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".gu-graph-connect")).toBeNull();
    fire("clickNode", { node: "gavin" });
    expect(onConnect).not.toHaveBeenCalled();
  });

  it("dropping a dragged node pins it, and a new result keeps it where it was dropped", async () => {
    const onPin = vi.fn();
    let graph: MultiDirectedGraph | undefined;
    const onReady = (api: { graph: MultiDirectedGraph } | null) => {
      if (api) graph = api.graph;
    };
    const view = await started({ onPin, onReady });
    fire("downNode", { node: "gavin", event: at(0, 0) });
    fire("nodeDragStart", { node: "gavin", event: at(1, 0) });
    fire("moveBody", { event: at(40, 0) });
    graph!.mergeNodeAttributes("gavin", { x: 123, y: -45 });
    fire("nodeDragEnd", { node: "gavin", event: at(40, 0) });
    fire("upNode", { node: "gavin", event: at(40, 0) });
    expect(onPin).toHaveBeenCalledWith("gavin");

    const first = graph;
    view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, onPin, onReady }));
    await waitFor(() => expect(graph).not.toBe(first));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(graph!.getNodeAttributes("gavin")).toMatchObject({ x: 123, y: -45, fixed: true });
    expect(graph!.getNodeAttribute("richard", "fixed")).toBeFalsy();
  });

  it("unpin releases a pin the view holds itself: the next result lays the node out again", async () => {
    let api: GraphViewApi | undefined;
    const onReady = (given: GraphViewApi | null) => {
      if (given) api = given;
    };
    const view = await started({ onReady });
    fire("downNode", { node: "gavin", event: at(0, 0) });
    fire("nodeDragStart", { node: "gavin", event: at(1, 0) });
    fire("moveBody", { event: at(40, 0) });
    api!.graph.mergeNodeAttributes("gavin", { x: 123, y: -45 });
    fire("nodeDragEnd", { node: "gavin", event: at(40, 0) });
    fire("upNode", { node: "gavin", event: at(40, 0) });
    act(() => api!.unpin("gavin"));
    expect(api!.graph.getNodeAttribute("gavin", "fixed")).toBeFalsy();

    const first = api!.graph;
    view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, onReady }));
    await waitFor(() => expect(api!.graph).not.toBe(first));
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(api!.graph.getNodeAttribute("gavin", "fixed")).toBeFalsy();
    expect(api!.graph.getNodeAttributes("gavin")).not.toMatchObject({ x: 123, y: -45 });
  });

  it("unpin leaves a pin given through pinnedIds alone, and an api whose view went does nothing", async () => {
    let api: GraphViewApi | undefined;
    const onReady = (given: GraphViewApi | null) => {
      if (given) api = given;
    };
    const view = await started({ pinnedIds: ["richard"], onReady });
    // The next result holds the app's pin
    const first = api!;
    view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, pinnedIds: ["richard"], onReady }));
    await waitFor(() => expect(api).not.toBe(first));
    expect(api!.graph.getNodeAttribute("richard", "fixed")).toBe(true);
    act(() => api!.unpin("richard"));
    expect(api!.graph.getNodeAttribute("richard", "fixed")).toBe(true);
    // Without pinnedIds the view keeps its own pins; an api of a view that went changes none of them
    const second = api!;
    view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, onReady }));
    await waitFor(() => expect(api).not.toBe(second));
    expect(api!.graph.getNodeAttribute("richard", "fixed")).toBe(true);
    second.unpin("richard");
    const third = api!;
    view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, onReady }));
    await waitFor(() => expect(api).not.toBe(third));
    expect(api!.graph.getNodeAttribute("richard", "fixed")).toBe(true);
  });

  it("unpin during a layout keeps the node out of the pins the layout places again when it stops", async () => {
    let api: GraphViewApi | undefined;
    const onReady = (given: GraphViewApi | null) => {
      if (given) api = given;
    };
    const view = await started({ onReady });
    fire("downNode", { node: "gavin", event: at(0, 0) });
    fire("nodeDragStart", { node: "gavin", event: at(1, 0) });
    fire("moveBody", { event: at(40, 0) });
    fire("nodeDragEnd", { node: "gavin", event: at(40, 0) });
    fire("upNode", { node: "gavin", event: at(40, 0) });
    // The next result lays out in the worker, with gavin held where he was dropped
    view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, layout: "classic", onReady }));
    await waitFor(() => expect(runs.at(-1)?.running).toBe(true));
    expect(api!.graph.getNodeAttribute("gavin", "fixed")).toBe(true);
    act(() => api!.unpin("gavin"));
    act(() => runs.at(-1)!.stop());
    expect(api!.graph.getNodeAttribute("gavin", "fixed")).toBeFalsy();
  });

  it("a controlled pinnedIds keeps a node's position through the next layout, dragged or not", async () => {
    let graph: MultiDirectedGraph | undefined;
    const onReady = (api: { graph: MultiDirectedGraph } | null) => {
      if (api) graph = api.graph;
    };
    const view = await started({ pinnedIds: ["richard"], onReady });
    const { x, y } = graph!.getNodeAttributes("richard");
    const first = graph;
    view.rerender(ui({ nodes: [...pipers.nodes], edges: pipers.edges, pinnedIds: ["richard"], onReady }));
    await waitFor(() => expect(graph).not.toBe(first));
    expect(graph!.getNodeAttributes("richard")).toMatchObject({ x, y, fixed: true });
  });
});

describe("GraphView emphasis", () => {
  const last = () => fake.selects[fake.selects.length - 1];

  it("highlight lights the matching nodes; an empty text lights none", async () => {
    const view = await started({ highlight: "rich" });
    await waitFor(() => expect([...(last().emphasis?.lit ?? [])]).toEqual(["richard"]));
    view.rerender(ui({ highlight: "" }));
    await waitFor(() => expect(last().emphasis?.lit ?? null).toBeNull());
  });

  it("match hands the renderer its nodes and edges as sets; null or a match of nothing is no match", async () => {
    const view = await started({ match: { nodes: ["richard", "gavin"], edges: ["e2"] } });
    await waitFor(() => expect(last().emphasis?.match).toEqual({ nodes: new Set(["richard", "gavin"]), edges: new Set(["e2"]) }));
    // The same ids in a new object: nothing is written again
    const writes = fake.selects.length;
    view.rerender(ui({ match: { nodes: ["richard", "gavin"], edges: ["e2"] } }));
    await act(async () => {});
    expect(fake.selects.length).toBe(writes);
    view.rerender(ui({ match: { nodes: [], edges: [] } }));
    await waitFor(() => expect(last().emphasis?.match).toBeNull());
    view.rerender(ui({ match: { nodes: ["gavin"], edges: [] } }));
    await waitFor(() => expect(last().emphasis?.match).toEqual({ nodes: new Set(["gavin"]), edges: new Set() }));
    view.rerender(ui({ match: null }));
    await waitFor(() => expect(last().emphasis?.match).toBeNull());
  });

  it("hiddenCategories hides the nodes of those categories, without a new layout", async () => {
    const view = await started({ hiddenCategories: ["Company"] });
    await waitFor(() => expect([...(last().emphasis?.hidden ?? [])]).toEqual(["pied-piper"]));
    const graph = document.querySelector(".gu-graph")!;
    view.rerender(ui({ hiddenCategories: [] }));
    await waitFor(() => expect(last().emphasis?.hidden?.size ?? 0).toBe(0));
    expect(graph).toHaveAttribute("data-layout", "done");
  });

  it("the legend's hide buttons reach onToggleCategory: a label by its name, the Other bucket as null", async () => {
    const result: GraphData = {
      edges: [],
      nodes: [
        { id: "p", labels: ["Person"], properties: { name: "Richard" } },
        { id: "bare", labels: [], properties: { name: "bare" } },
      ],
    };
    const onToggleCategory = vi.fn();
    await started({ ...result, hiddenCategories: [], onToggleCategory });
    fireEvent.click(screen.getByRole("button", { name: "Hide Person" }));
    fireEvent.click(screen.getByRole("button", { name: "Hide Other" }));
    expect(onToggleCategory.mock.calls).toEqual([["Person"], [null]]);
  });

  it("null hides only the Other bucket and a label named Other hides only its own nodes", async () => {
    const labels = ["Other", ...Array.from({ length: 7 }, (_, i) => `A${i + 1}`), "Z1"];
    const result: GraphData = {
      edges: [],
      nodes: [...labels.map((l) => ({ id: `n-${l}`, labels: [l], properties: { name: l } })), { id: "bare", labels: [], properties: { name: "bare" } }],
    };
    const hidden = () => [...(last().emphasis?.hidden ?? [])].sort();
    const view = await started({ ...result, hiddenCategories: [null] });
    // Eight slots go in name order: A1 to A7 and Other hold one each; Z1 overflows into the Other bucket with the unlabelled node
    await waitFor(() => expect(hidden()).toEqual(["bare", "n-Z1"]));
    view.rerender(ui({ ...result, hiddenCategories: ["Other"] }));
    await waitFor(() => expect(hidden()).toEqual(["n-Other"]));
  });

  it("a box drag selects the nodes inside it, in box mode or with Shift", async () => {
    const onSelectMany = vi.fn();
    const view = await started({ onSelectMany, selectionMode: "box" });
    // The fake projects every node onto its graph position: put two in the box and one outside
    const graph = () => document.querySelector(".gu-graph")!;
    expect(graph()).toBeTruthy();
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    expect(onSelectMany).toHaveBeenCalledTimes(1);
    expect(onSelectMany.mock.calls[0][0].sort()).toEqual(["gavin", "pied-piper", "richard"]);
    expect(onSelectMany.mock.calls[0][1]).toBe("box");
    expect([...(last().emphasis?.many ?? [])].sort()).toEqual(["gavin", "pied-piper", "richard"]);

    // In click mode a plain drag pans; with Shift it boxes
    view.rerender(ui({ onSelectMany, selectionMode: "click" }));
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    expect(onSelectMany).toHaveBeenCalledTimes(1);
    const shifted = { ...at(-1000, -1000), original: { button: 0, shiftKey: true, preventDefault: vi.fn() } };
    fire("downStage", { event: shifted });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    expect(onSelectMany).toHaveBeenCalledTimes(2);
  });

  it("in box mode, a press on a relationship that drifts a few pixels is a click: it selects the relationship", async () => {
    const onSelectMany = vi.fn();
    const onSelect = vi.fn();
    await started({ onSelectMany, onSelect, selectionMode: "box" });
    fire("downEdge", { edge: "e1", event: at(100, 100) });
    fire("moveBody", { event: at(103, 102) });
    fire("upEdge", { edge: "e1", event: at(103, 102) });
    fire("clickEdge", { edge: "e1", event: at(103, 102) });
    expect(onSelect).toHaveBeenLastCalledWith("e1");
    expect(onSelectMany).not.toHaveBeenCalled();
  });

  it("a box drag that starts on a relationship boxes too, and its lift selects no relationship", async () => {
    const onSelectMany = vi.fn();
    const onSelect = vi.fn();
    await started({ onSelectMany, onSelect, selectionMode: "box" });
    fire("downEdge", { edge: "e1", event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upEdge", { edge: "e1", event: at(1000, 1000) });
    expect(onSelectMany).toHaveBeenCalledTimes(1);
    fire("clickEdge", { edge: "e1", event: at(1000, 1000) });
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("the stage click that ends a short box drag keeps the box selection; a later one clears it", async () => {
    const onSelect = vi.fn();
    await started({ onSelectMany: () => {}, onSelect, selectionMode: "box" });
    // A drag of few moves: Sigma reports it as a click on the stage after the up
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    fire("clickStage", { event: at(1000, 1000) });
    expect([...(last().emphasis?.many ?? [])].sort()).toEqual(["gavin", "pied-piper", "richard"]);
    expect(onSelect).not.toHaveBeenCalled();
    const now = performance.now();
    vi.spyOn(performance, "now").mockReturnValue(now + IGNORE_CLICKS_MS + 1);
    try {
      fire("clickStage", { event: at(0, 0) });
    } finally {
      vi.restoreAllMocks();
    }
    expect(onSelect).toHaveBeenCalledWith(null);
    expect(last().emphasis?.many?.size ?? 0).toBe(0);
  });

  it("inside the 400 ms after a box drag, only its own lift is no click: a click elsewhere selects", async () => {
    const onSelect = vi.fn();
    await started({ onSelectMany: () => {}, onSelect, selectionMode: "box" });
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    fire("clickStage", { event: at(1000, 1000) });
    expect(onSelect).not.toHaveBeenCalled();
    fire("clickNode", { node: "gavin", event: at(200, 200) });
    expect(onSelect).toHaveBeenCalledWith("gavin");
  });

  it("a double click right after a box drag or a node drop is a click: Sigma counted the drag's own lift as the first", async () => {
    const onSelect = vi.fn();
    const onDoubleClick = vi.fn();
    await started({ onSelectMany: () => {}, onSelect, onDoubleClick, selectionMode: "box" });
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    fire("clickStage", { event: at(1000, 1000) });
    const second = at(200, 200);
    fire("downNode", { node: "gavin", event: second });
    fire("doubleClickNode", { node: "gavin", event: second });
    expect(onSelect).toHaveBeenCalledWith("gavin");
    expect(onDoubleClick).not.toHaveBeenCalled();
    expect(second.preventSigmaDefault).toHaveBeenCalled();
    // A node dragged and dropped: the same
    fire("downNode", { node: "richard", event: at(0, 0) });
    fire("nodeDragStart", { node: "richard", event: at(1, 0) });
    fire("moveBody", { event: at(40, 0) });
    fire("nodeDragEnd", { node: "richard", event: at(40, 0) });
    fire("upNode", { node: "richard", event: at(40, 0) });
    fire("downNode", { node: "pied-piper", event: at(300, 300) });
    fire("doubleClickNode", { node: "pied-piper", event: at(300, 300) });
    expect(onSelect).toHaveBeenLastCalledWith("pied-piper");
    expect(onDoubleClick).not.toHaveBeenCalled();
    // A double click of its own is still one
    fire("doubleClickNode", { node: "gavin", event: at(200, 200) });
    expect(onDoubleClick).toHaveBeenCalledWith({ kind: "node", id: "gavin" });
  });

  it("a click a busy page handles past Sigma's 300 ms after a box drag is still a click, not a double click with the lift", async () => {
    const onSelect = vi.fn();
    const onDoubleClick = vi.fn();
    await started({ onSelectMany: () => {}, onSelect, onDoubleClick, selectionMode: "box" });
    const now = vi.spyOn(performance, "now").mockReturnValue(10_000);
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    fire("clickStage", { event: at(1000, 1000) });
    // The main thread was busy: the next click is handled 400 ms on, before Sigma's own reset of its click count ran
    now.mockReturnValue(10_400);
    fire("downNode", { node: "gavin", event: at(200, 200) });
    fire("doubleClickNode", { node: "gavin", event: at(200, 200) });
    now.mockRestore();
    expect(onSelect).toHaveBeenCalledWith("gavin");
    expect(onDoubleClick).not.toHaveBeenCalled();
  });

  it("a real double click after a box drag that ended over a float is still a double click: two presses came after it", async () => {
    const onSelect = vi.fn();
    const onDoubleClick = vi.fn();
    await started({ onSelectMany: () => {}, onSelect, onDoubleClick, selectionMode: "box" });
    // The box ends over the legend: the browser's click after it lands there, and Sigma counts none
    fire("downStage", { event: at(-1000, -1000) });
    fire("moveBody", { event: at(1000, 1000) });
    fire("upStage", { event: at(1000, 1000) });
    fire("downNode", { node: "gavin", event: at(200, 200) });
    fire("clickNode", { node: "gavin", event: at(200, 200) });
    fire("downNode", { node: "gavin", event: at(200, 200) });
    fire("doubleClickNode", { node: "gavin", event: at(200, 200) });
    expect(onDoubleClick).toHaveBeenCalledWith({ kind: "node", id: "gavin" });
  });

  it("a double tap after a touch drag is still a double tap", async () => {
    const onDoubleClick = vi.fn();
    await started({ onDoubleClick });
    fire("downNode", { node: "richard", event: at(0, 0, true) });
    fire("nodeDragStart", { node: "richard", event: at(1, 0, true) });
    fire("moveBody", { event: at(40, 0, true) });
    fire("nodeDragEnd", { node: "richard", event: at(40, 0, true) });
    fire("upNode", { node: "richard", event: at(40, 0, true) });
    fire("downNode", { node: "gavin", event: at(200, 200, true) });
    fire("upNode", { node: "gavin", event: at(200, 200, true) });
    fire("downNode", { node: "gavin", event: at(200, 200, true) });
    fire("doubleClickNode", { node: "gavin", event: at(200, 200, true) });
    expect(onDoubleClick).toHaveBeenCalledWith({ kind: "node", id: "gavin" });
  });

  it("a controlled selectedIds is what the renderer shows", async () => {
    await started({ selectedIds: ["gavin", "richard"] });
    await waitFor(() => expect([...(last().emphasis?.many ?? [])]).toEqual(["gavin", "richard"]));
  });
});

describe("GraphView's 2.5D lower layer (hide)", () => {
  // Pied Piper (a Company) on the lower layer, joined only to Richard; kosmeo's layers, written by hand
  const lowerPiedPiper = {
    layer: Int8Array.from([0, 0, -1]),
    opacity: Float32Array.from([1, 1, 0.25]),
    derived: new Uint32Array(),
    hidden: { kind: "node" as const, type: "Company", score: 1, candidates: [] },
  };

  async function layered(props: Partial<GraphViewProps>) {
    let api: InternalGraphViewApi | null = null;
    const view = await started({ hide: "auto", onReady: (a) => void (api = a as InternalGraphViewApi), ...props });
    await waitFor(() => expect(api).not.toBeNull());
    act(() => api!.showLayers(lowerPiedPiper));
    return view;
  }

  it("a click on a lowered node is a click on the stage: it selects nothing", async () => {
    const onSelect = vi.fn();
    await layered({ onSelect });
    fire("clickNode", { node: "pied-piper" });
    expect(onSelect).toHaveBeenLastCalledWith(null);
    fire("clickNode", { node: "gavin" });
    expect(onSelect).toHaveBeenLastCalledWith("gavin");
  });

  it("the keyboard cursor skips lowered nodes, until a selection raises them", async () => {
    const view = await layered({});
    const user = userEvent.setup();
    const status = screen.getByRole("status", { name: "Graph cursor" });
    await user.tab();
    await user.keyboard("{End}");
    expect(status).toHaveTextContent("Gavin, Person, 2 of 2");
    // Richard selected raises his neighbour on the lower layer
    view.rerender(ui({ hide: "auto", selectedId: "richard" }));
    await user.keyboard("{End}");
    expect(status).toHaveTextContent("Pied Piper, Company, 3 of 3");
  });

  it("describes the lower layer to assistive technology, and the legend marks its type, with a way back on top", async () => {
    const onHideChange = vi.fn();
    await layered({ onHideChange });
    const canvas = screen.getByRole("group", { name: "Graph canvas" });
    expect(canvas).toHaveAccessibleDescription(expect.stringContaining("Company nodes are on a lower layer, drawn faint"));
    const row = screen.getByText("Company").closest("li")!;
    expect(row).toHaveAttribute("data-lowered", "true");
    expect(row).toHaveTextContent("lower layer");
    await userEvent.setup().click(screen.getByRole("button", { name: "Lower layer Company" }));
    expect(onHideChange).toHaveBeenCalledWith(null);
  });

  it("with several types hidden: each is described, marked and reported, and on top brings back only its own", async () => {
    const onHideChange = vi.fn();
    const onHideResult = vi.fn();
    let api: InternalGraphViewApi | null = null;
    await started({
      hide: { node: ["Company", "Person"], edge: "FOUNDED" },
      onHideChange,
      onHideResult,
      onReady: (a) => void (api = a as InternalGraphViewApi),
    });
    await waitFor(() => expect(api).not.toBeNull());
    const scored = { score: 1, hiddenNodes: 1 };
    const hiddenTypes = [
      { kind: "node" as const, type: "Company", ...scored },
      { kind: "node" as const, type: "Person", ...scored },
      { kind: "edge" as const, type: "FOUNDED", ...scored },
    ];
    act(() => api!.showLayers({ ...lowerPiedPiper, hiddenTypes }));
    expect(onHideResult).toHaveBeenLastCalledWith({
      hidden: { kind: "node", type: "Company" },
      hiddenTypes: hiddenTypes.map(({ kind, type }) => ({ kind, type })),
    });
    const canvas = screen.getByRole("group", { name: "Graph canvas" });
    expect(canvas).toHaveAccessibleDescription(expect.stringContaining("Company and Person nodes are on a lower layer"));
    expect(canvas).toHaveAccessibleDescription(expect.stringContaining("FOUNDED relationships are on a lower layer"));
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Lower layer Person" }));
    expect(onHideChange).toHaveBeenLastCalledWith({ node: "Company", edge: "FOUNDED" });
    await user.click(screen.getByRole("button", { name: "Lower layer Company" }));
    expect(onHideChange).toHaveBeenLastCalledWith({ node: "Person", edge: "FOUNDED" });
  });

  it("shows nothing of it without `hide`: one layer, as before", async () => {
    let api: InternalGraphViewApi | null = null;
    await started({ onReady: (a) => void (api = a as InternalGraphViewApi) });
    await waitFor(() => expect(api).not.toBeNull());
    act(() => api!.showLayers(lowerPiedPiper));
    expect(screen.getByRole("group", { name: "Graph canvas" })).not.toHaveAccessibleDescription(expect.stringContaining("lower layer"));
    expect(screen.getByText("Company").closest("li")).not.toHaveAttribute("data-lowered");
  });
});

describe("GraphView captions from the CategoryProvider", () => {
  const caption = (node: { id: string }) => `#${node.id}`;

  it("names the nodes, matches the highlight and reads the cursor out by the provider's caption", async () => {
    let graph: MultiDirectedGraph | null = null;
    render(
      <ThemeProvider>
        <CategoryProvider caption={caption}>
          <GraphView nodes={pipers.nodes} edges={pipers.edges} layout="circular" highlight="#gav" onReady={(api) => void (api && (graph = api.graph))} />
        </CategoryProvider>
      </ThemeProvider>,
    );
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(graph!.getNodeAttribute("richard", "label")).toBe("#richard");
    // "#gav" is only in the caption: no name, label or property holds it
    await waitFor(() => expect([...(fake.selects.at(-1)?.emphasis?.lit ?? [])]).toEqual(["gavin"]));
    const user = userEvent.setup();
    const status = screen.getByRole("status", { name: "Graph cursor" });
    await user.tab();
    await user.keyboard("{Home}");
    expect(status).toHaveTextContent("#richard, Person, 1 of 3");
    await user.keyboard("r");
    // The default relationship caption names both ends by the provider's caption
    expect(status).toHaveTextContent("FOUNDED, #richard to #pied-piper, relationship 1 of 2");
  });

  it("a relationshipCaption replaces the relationship's read-out", async () => {
    render(
      <ThemeProvider>
        <CategoryProvider relationshipCaption={(edge) => `edge ${edge.id}`}>
          <GraphView nodes={pipers.nodes} edges={pipers.edges} layout="circular" />
        </CategoryProvider>
      </ThemeProvider>,
    );
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    const user = userEvent.setup();
    const status = screen.getByRole("status", { name: "Graph cursor" });
    await user.tab();
    await user.keyboard("{Home}r");
    expect(status).toHaveTextContent("edge e1, relationship 1 of 2");
  });
});

describe("GraphView without providers", () => {
  it("draws nodes and edges with no provider, names and reads them by the default caption", async () => {
    const { GraphView: BareGraphView } = await import("../../src/graph/GraphView.js");
    delete document.documentElement.dataset.theme;
    let graph: MultiDirectedGraph | null = null;
    render(<BareGraphView nodes={pipers.nodes} edges={pipers.edges} layout="circular" onReady={(api) => void (api && (graph = api.graph))} />);
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
    expect(graph!.order).toBe(3);
    expect(graph!.size).toBe(2);
    expect(graph!.getNodeAttribute("richard", "label")).toBe("Richard");
    expect(document.documentElement.dataset.theme).toBeUndefined();
    const user = userEvent.setup();
    await user.tab();
    await user.keyboard("{Home}");
    expect(screen.getByRole("status", { name: "Graph cursor" })).toHaveTextContent("Richard, Person, 1 of 3");
  });

  it("says so in its own words without nodes, or with none; a placeholder takes the graph's place", async () => {
    const { GraphView: BareGraphView } = await import("../../src/graph/GraphView.js");
    const { VIEW_NOTES } = await import("../../src/graph/texts.js");
    const view = render(<BareGraphView />);
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.empty);
    view.rerender(<BareGraphView nodes={[]} edges={[]} />);
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.noGraph);
    // A note given as undefined keeps its default; one given replaces it
    view.rerender(<BareGraphView nodes={[]} edges={[]} notes={{ noGraph: undefined }} />);
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.noGraph);
    view.rerender(<BareGraphView nodes={[]} edges={[]} notes={{ noGraph: "Nothing here." }} />);
    expect(screen.getByRole("status")).toHaveTextContent("Nothing here.");
    view.rerender(<BareGraphView nodes={pipers.nodes} edges={pipers.edges} placeholder={<p>Loading</p>} />);
    expect(screen.getByText("Loading")).toBeInTheDocument();
    expect(document.querySelector(".gu-graph-stage")).toBeNull();
    // 0 is content too
    view.rerender(<BareGraphView nodes={pipers.nodes} edges={pipers.edges} placeholder={0} />);
    expect(document.querySelector(".gu-graph")).toHaveTextContent(/^0$/);
    expect(document.querySelector(".gu-graph-stage")).toBeNull();
  });

  it("the package's GraphStage draws with no provider too", async () => {
    const { GraphStage } = await import("../../src/index.js");
    render(<GraphStage nodes={pipers.nodes} edges={pipers.edges} layout="circular" />);
    await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
  });
});
