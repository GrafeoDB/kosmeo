import type { MultiDirectedGraph } from "graphology";
import type Sigma from "sigma";
import type { MouseCoords, SigmaEvents } from "sigma/types";
import { addsToSelection, nodesInBox, nodesInPolygon, type GraphTarget } from "./interaction.js";

/** A touch held this long without moving opens the context menu. */
export const LONG_PRESS_MS = 500;
/** Clicks this soon after a long press ends are its own lift, not a click; after a box drag, only one at its end. */
export const IGNORE_CLICKS_MS = 400;
/** The lasso keeps a point of the pointer's path this far from the last one, in pixels: the hit test's cost stays bounded. */
export const LASSO_STEP = 4;
/** How far a pressed pointer may drift and still count as held in place (a long press, a click), in pixels. */
const STILL_TOLERANCE = 10;
/**
 * Sigma's edge picking padding: 26, which picks 13px on each side of the line (measured: 24 reaches only 11px), so a
 * 1px hairline is a target of about 27px for every pointer, past WCAG 2.5.8's 24px. A wider band costs nothing per
 * frame, and a node drawn over a relationship still wins.
 */
export const EDGE_PICKING_PADDING = 26;

/**
 * Up to this many relationships, a view with `onSelect` alone picks them. Picking draws every relationship again into
 * Sigma's picking buffer each frame, at this padding: nothing measurable on a GPU, but on software rendering (Chrome's
 * SwiftShader, 1,000 nodes) a pan's 95th percentile frame took 67 ms at 2,000 relationships, 100 ms at 3,000, 167 ms at
 * 5,000 (83 ms without picking) and 850 ms at 25,000 (333 ms without). 3,000 keeps a picked pan at 10 frames a second.
 * Above the cap the keyboard cursor reaches every relationship, and the results table those a query returns.
 */
export const EDGE_PICKING_MAX = 3000;

/** Whether relationships report pointer events: for a menu or a double click always, as in 0.3.1; for a selection up to the cap. */
export function picksEdges(view: Pick<GestureView, "onSelect" | "onContextMenu" | "onDoubleClick">, size: number): boolean {
  return !!(view.onContextMenu || view.onDoubleClick || (view.onSelect && size <= EDGE_PICKING_MAX));
}

/** What the gestures read from the view at each event, so a new prop never rewires them. */
export interface GestureView {
  selectionMode: "click" | "box" | "lasso";
  /** The node a connect starts from, while one is under way. */
  connecting: string | null;
  /** Given, a click on a relationship selects it, and Shift+click (Ctrl+click, Cmd+click on macOS) a node toggles it in the selection. */
  onSelect?(id: string | null): void;
  onSelectMany?(ids: string[], by: "box" | "click" | "lasso", edges: (string | [string, string])[]): void;
  onContextMenu?(target: GraphTarget, point: { x: number; y: number }): void;
  onDoubleClick?(target: GraphTarget): void;
  /** The box-select rectangle, the lasso's path and the connect hairline, drawn without a React render per pointer move. */
  box: HTMLElement | null;
  lasso: SVGPolygonElement | null;
  line: SVGLineElement | null;
}

export interface GestureActions {
  view(): GestureView;
  select(id: string | null): void;
  selectMany(ids: string[], by: "box" | "lasso"): void;
  /** Shift+click (Ctrl+click, Cmd+click on macOS): the node goes into the selection, or out of it. */
  toggleMany(id: string): void;
  connect(target: string): void;
  cancelConnect(): void;
  dragStart(): void;
  /** A dragged node moved: Sigma has written its new place to the graph. */
  dragMove(id: string): void;
  dropped(id: string): void;
}

type Point = { x: number; y: number };

/**
 * Sigma's pointer events turned into the view's gestures: click and stage click select (or finish a connect), a
 * click on a relationship selects it, Shift+click (Ctrl+click, or Cmd+click on macOS) toggles a node in the selection,
 * right-click and a touch long press open the context menu, a double click reports its target, a drag on the stage in
 * box mode (or with Shift) selects the nodes in its rectangle, in lasso mode those inside its path (Escape cancels it),
 * and a dropped node is reported for pinning. Returns the function that takes them off the Sigma again.
 */
export function wireGestures(sigma: Sigma, graph: MultiDirectedGraph, stage: HTMLElement, actions: GestureActions): () => void {
  // The view keeps its Sigma across results: each graph's gestures come off it again (the returned function)
  const off: (() => void)[] = [];
  const on = <E extends keyof SigmaEvents>(event: E, fn: SigmaEvents[E]) => {
    sigma.on(event, fn);
    off.push(() => sigma.removeListener(event, fn));
  };
  let ignoreUntil = 0;
  // Where a box drag ended, until its own click (Sigma reports a drag of few moves as one) comes or the window ends
  let boxLift: { at: Point; until: number } | null = null;
  // When the last box drag or node drop ended. Sigma counts the browser's click after it, so a deliberate click
  // within its double-click time reaches the view as a double click
  let dragEnded = Number.NEGATIVE_INFINITY;
  // Presses on the graph since then: a deliberate click is one, a real double click two
  let pressesSince = 0;
  let press: ReturnType<typeof setTimeout> | null = null;
  // The pointer from its down to its up: where it went down, with which button, and whether it left the tolerance
  let pointer: { at: Point; left: boolean; moved: boolean } | null = null;
  // Sigma starts its drag session on any move after a down on a node; it counts as a drag past the tolerance only
  let dragging = false;
  let box: { x0: number; y0: number; x1: number; y1: number } | null = null;
  // The lasso's path in stage pixels while one is drawn
  let lasso: Point[] | null = null;
  // Escape ended a lasso under way: until the lift the moves don't pan, and the lift's click is no clear
  let escaped = false;

  const ignored = () => performance.now() < ignoreUntil;
  /** Whether a click is the lift of the box drag just ended: there, and in the window. It is taken only once. */
  const liftOfBox = (e: MouseCoords) => {
    const lift = boxLift;
    boxLift = null;
    return lift !== null && performance.now() < lift.until && Math.hypot(e.x - lift.at.x, e.y - lift.at.y) <= STILL_TOLERANCE;
  };
  const stageTarget = (at: Point): GraphTarget => ({ kind: "stage", graph: sigma.viewportToGraph({ x: at.x, y: at.y }) });
  const menu = (target: GraphTarget, e: MouseCoords) => {
    const open = actions.view().onContextMenu;
    if (!open || ignored()) return;
    e.original.preventDefault();
    const rect = stage.getBoundingClientRect();
    open(target, { x: rect.left + e.x, y: rect.top + e.y });
  };
  const endPress = () => {
    if (press) clearTimeout(press);
    press = null;
  };
  const drawBox = () => {
    const el = actions.view().box;
    if (!el) return;
    if (!box) {
      delete el.dataset.on;
      return;
    }
    el.dataset.on = "";
    el.style.left = `${Math.min(box.x0, box.x1)}px`;
    el.style.top = `${Math.min(box.y0, box.y1)}px`;
    el.style.width = `${Math.abs(box.x1 - box.x0)}px`;
    el.style.height = `${Math.abs(box.y1 - box.y0)}px`;
  };

  const drawLasso = () => {
    const el = actions.view().lasso;
    if (!el) return;
    el.toggleAttribute("data-on", lasso !== null);
    el.setAttribute("points", lasso ? lasso.map(({ x, y }) => `${x},${y}`).join(" ") : "");
  };
  /** Where the shown nodes are on the stage, for a box or a lasso. */
  const shownPositions = () => {
    const positions = new Map<string, Point>();
    graph.forEachNode((node, attrs) => {
      if (!sigma.getNodeState(node).isHidden) positions.set(node, sigma.graphToViewport({ x: attrs.x, y: attrs.y }));
    });
    return positions;
  };

  // The connect hairline, from the node it starts on to the last pointer position
  let hairTo: Point | null = null;
  const drawHairline = () => {
    const { connecting, line } = actions.view();
    if (connecting === null || !line || !hairTo || !graph.hasNode(connecting)) return;
    const from = sigma.graphToViewport({ x: graph.getNodeAttribute(connecting, "x"), y: graph.getNodeAttribute(connecting, "y") });
    line.setAttribute("x1", String(from.x));
    line.setAttribute("y1", String(from.y));
    line.setAttribute("x2", String(hairTo.x));
    line.setAttribute("y2", String(hairTo.y));
  };

  const down = (target: () => GraphTarget, e: MouseCoords, onStage: boolean) => {
    endPress();
    // A press of its own: its click is a deliberate one, not a box drag's lift
    boxLift = null;
    pressesSince++;
    const original = e.original;
    const touch = "touches" in original;
    const left = touch || original.button === 0;
    pointer = { at: { x: e.x, y: e.y }, left, moved: false };
    if (touch && original.touches.length === 1) {
      press = setTimeout(() => {
        press = null;
        menu(target(), e);
        // Until the finger lifts, and a moment after, the lift's own tap is no click
        ignoreUntil = Number.POSITIVE_INFINITY;
      }, LONG_PRESS_MS);
    }
    const shift = !touch && original.shiftKey;
    const mode = actions.view().selectionMode;
    // In lasso mode Shift+drag is a lasso too
    if (onStage && left && mode === "lasso") lasso = [{ x: e.x, y: e.y }];
    else if (onStage && left && (mode === "box" || shift)) box = { x0: e.x, y0: e.y, x1: e.x, y1: e.y };
  };

  const up = () => {
    endPress();
    // A drag past the same tolerance as a click and a long press; less is a click
    const dragged = pointer?.moved ?? false;
    pointer = null;
    if (ignoreUntil === Number.POSITIVE_INFINITY) ignoreUntil = performance.now() + IGNORE_CLICKS_MS;
    // The lift of a lasso Escape cancelled: its click keeps the selection as it was
    if (escaped) {
      escaped = false;
      if (hairTo) boxLift = { at: hairTo, until: performance.now() + IGNORE_CLICKS_MS };
      return;
    }
    if (lasso) {
      const path = lasso;
      lasso = null;
      drawLasso();
      // A press without a drag, or a path too short to enclose anything, is a click
      if (!dragged || path.length < 3) return;
      boxLift = { at: hairTo ?? path[path.length - 1], until: performance.now() + IGNORE_CLICKS_MS };
      dragEnded = performance.now();
      pressesSince = 0;
      actions.selectMany(nodesInPolygon(shownPositions(), path), "lasso");
      return;
    }
    if (!box) return;
    const done = box;
    box = null;
    drawBox();
    // A press without a drag is a click, which the stage or relationship click handles
    if (!dragged) return;
    // Sigma reports a drag of few moves as a click too: that click is the box's own lift, not a clear
    boxLift = { at: { x: done.x1, y: done.y1 }, until: performance.now() + IGNORE_CLICKS_MS };
    dragEnded = performance.now();
    pressesSince = 0;
    actions.selectMany(nodesInBox(shownPositions(), done), "box");
  };

  // A node on the lower layer (2.5D) is not there for the pointer until the selection raises it: a press, click,
  // right click or double click on it is one on the stage
  const lowered = (node: string) => graph.getNodeAttribute(node, "background") === true && !(sigma.getNodeState(node) as { isRaised?: boolean }).isRaised;
  on("downNode", ({ node, event }) => (lowered(node) ? down(() => stageTarget(event), event, true) : down(() => ({ kind: "node", id: node }), event, false)));
  // A relationship's 27px band covers much of a dense stage: a box drag starts on it as on the empty stage
  on("downEdge", ({ edge, event }) => down(() => ({ kind: "edge", id: edge }), event, true));
  on("downStage", ({ event }) => down(() => stageTarget(event), event, true));
  on("upNode", up);
  on("upEdge", up);
  on("upStage", up);

  on("moveBody", ({ event }) => {
    if (pointer && !pointer.moved && Math.hypot(event.x - pointer.at.x, event.y - pointer.at.y) > STILL_TOLERANCE) {
      pointer.moved = true;
      endPress();
      if (dragging && pointer.left) actions.dragStart();
    }
    if (box) {
      // The drag draws the rectangle instead of panning the camera
      event.preventSigmaDefault();
      box.x1 = event.x;
      box.y1 = event.y;
      drawBox();
    }
    // A lasso draws its path instead of panning, and so does the rest of a drag whose lasso Escape cancelled
    if (lasso || escaped) event.preventSigmaDefault();
    if (lasso) {
      const last = lasso[lasso.length - 1];
      if (Math.hypot(event.x - last.x, event.y - last.y) >= LASSO_STEP) lasso.push({ x: event.x, y: event.y });
      drawLasso();
    }
    hairTo = { x: event.x, y: event.y };
    drawHairline();
  });
  // A pan or zoom moves the node under a still pointer
  const camera = sigma.getCamera();
  camera.on("updated", drawHairline);
  off.push(() => camera.removeListener("updated", drawHairline));
  // Escape cancels a lasso under way, before the canvas's own Escape (which clears the cursor) sees it
  const escape = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || lasso === null || e.defaultPrevented) return;
    e.preventDefault();
    lasso = null;
    escaped = true;
    drawLasso();
  };
  window.addEventListener("keydown", escape, true);
  off.push(() => window.removeEventListener("keydown", escape, true));

  const clickNode = (node: string, add = false) => {
    const { connecting, onSelectMany } = actions.view();
    if (connecting === null && add && onSelectMany) actions.toggleMany(node);
    else if (connecting === null) actions.select(node);
    else if (node !== connecting) actions.connect(node);
  };
  // A relationship is selected as a node is; a connect under way takes only nodes
  const clickEdge = (edge: string) => {
    if (actions.view().connecting === null) actions.select(edge);
  };
  const addOf = (e: MouseCoords | undefined) => !!e?.original && !("touches" in e.original) && addsToSelection(e.original);
  const clickStage = () => {
    if (actions.view().connecting !== null) actions.cancelConnect();
    else actions.select(null);
  };
  on("clickNode", ({ node, event }) => {
    if (liftOfBox(event) || ignored()) return;
    if (lowered(node)) return clickStage();
    clickNode(node, addOf(event));
  });
  on("clickEdge", ({ edge, event }) => {
    // Shift+click (and Ctrl or Cmd) toggles nodes; one that lands on a line does nothing, so the selection stays
    if (liftOfBox(event) || ignored() || addOf(event)) return;
    clickEdge(edge);
  });
  on("clickStage", ({ event }) => {
    if (liftOfBox(event) || ignored()) return;
    clickStage();
  });

  on("rightClickNode", ({ node, event }) => menu(lowered(node) ? stageTarget(event) : { kind: "node", id: node }, event));
  on("rightClickEdge", ({ edge, event }) => menu({ kind: "edge", id: edge }, event));
  on("rightClickStage", ({ event }) => menu(stageTarget(event), event));

  const double = (target: GraphTarget, e: MouseCoords) => {
    // Right after a box drag or a node drop, with one press since, the first click Sigma counted was the drag's own
    // lift: this is one click. Two presses (a drag that ended over a float, a double tap after a touch drag) are a
    // double click. No time limit: Sigma's own reset of its count can run late on a busy page, pairing the lift with a
    // click well past its timeout, while one press since the drag means the lift is the other half either way
    if (pressesSince === 1 && dragEnded !== Number.NEGATIVE_INFINITY) {
      dragEnded = Number.NEGATIVE_INFINITY;
      e.preventSigmaDefault();
      if (ignored()) return;
      if (target.kind === "node") clickNode(target.id, addOf(e));
      else if (target.kind === "edge") clickEdge(target.id);
      else if (target.kind === "stage") clickStage();
      return;
    }
    const report = actions.view().onDoubleClick;
    if (!report) return;
    // The double click is the view's: the camera does not zoom on it too
    e.preventSigmaDefault();
    report(target);
  };
  on("doubleClickNode", ({ node, event }) => double(lowered(node) ? stageTarget(event) : { kind: "node", id: node }, event));
  on("doubleClickEdge", ({ edge, event }) => double({ kind: "edge", id: edge }, event));
  on("doubleClickStage", ({ event }) => double(stageTarget(event), event));

  on("nodeDragStart", ({ node, preventSigmaDefault }) => {
    // Only the primary button (or a finger) drags a node; a right press is a context menu. A lowered node is the stage,
    // and a located one is where it is: a drag must not look as if it changed that
    if ((pointer && !pointer.left) || lowered(node) || graph.getNodeAttribute(node, "located") === true) return preventSigmaDefault();
    dragging = true;
  });
  // Past the drag tolerance only: a click with a little jitter moves nothing but the node
  on("nodeDrag", ({ node }) => {
    if (dragging && pointer?.left && pointer.moved) actions.dragMove(node);
  });
  // Sigma ends the session before it reports the up: the pointer is still the one that went down
  on("nodeDragEnd", ({ node }) => {
    if (dragging && pointer?.moved && pointer.left) {
      actions.dropped(node);
      dragEnded = performance.now();
      pressesSince = 0;
    }
    dragging = false;
  });
  const cut = () => {
    endPress();
    // A box or lasso drag cut off midway leaves no rectangle or path on screen
    box = null;
    lasso = null;
    escaped = false;
    drawBox();
    drawLasso();
  };
  on("kill", cut);

  // Edge picking costs a pass per frame: on only for a view that reports edges (the view follows later changes). A
  // setting change refreshes every node and edge, so it is set only when it changes
  const edges = picksEdges(actions.view(), graph.size);
  if (sigma.getSetting("enableEdgeEvents") !== edges) sigma.setSetting("enableEdgeEvents", edges);
  if (sigma.getSetting("edgePickingPadding") !== EDGE_PICKING_PADDING) sigma.setSetting("edgePickingPadding", EDGE_PICKING_PADDING);

  return () => {
    off.splice(0).forEach((remove) => remove());
    cut();
  };
}
