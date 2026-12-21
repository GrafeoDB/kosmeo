import { createPopoverController, Popover, PopoverContent, PopoverTitle } from "@ui-sdk/react/popover";
import { Toggle } from "@ui-sdk/react/toggle";
import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useCategories } from "../colour/CategoryProvider.js";
import { buildGraph, categorise, paintGraph } from "../graph/model.js";
import type { Rect } from "../graph/fit.js";
import { addsToSelection, edgesAmong, nearestInDirection, type Direction } from "../graph/interaction.js";
import { prefersReducedMotion } from "../graph/motion.js";
import { slotShape, styleSize } from "../graph/shapes.js";
import { graphData, type EdgeInput, type GraphData, type NodeInput } from "../graph/data.js";
import { viewNotes, type ViewNotes } from "../graph/texts.js";
import { ViewNote } from "../page/ViewNote.js";
import { ViewDefaults } from "../graph/bare.js";
import { applyStyles } from "../style/label-style.js";
import { useTheme } from "../theme/ThemeProvider.js";
import type { Palette } from "../theme/types.js";
import { autoLinkDistance, type Clearance, type Point3 } from "./space.js";
import { placeInSpace, type PositionOf } from "../location/places.js";
import type { Faint, Layout3DRun, Scene3D, SceneNode } from "./scene3d.js";
import { hideResult, LOWER_OPACITY, type HiddenType, type HideChoice, type LayerData } from "../graph/layers.js";
import { isEditableTarget } from "../page/editable.js";
import { isSlotContent } from "../page/slot.js";
import { Tooltip } from "../page/Tooltip.js";
import type { FlyKeys } from "./fly.js";
import type { DensityLook, Drawing } from "../graph/density.js";
import type { LayoutRan, LayoutStopped } from "../graph/engine-run.js";
import { Meter } from "../graph/Meter.js";
import { hideFor, locatedLayout, threeDName } from "./names.js";
import type { FindPathAnswer, FindPathRequest } from "../path/index.js";
import { usePath } from "../path/use-path.js";

/** What `onReady` hands out once the nodes are placed: for tooling and end-to-end tests. */
export interface GraphView3DApi {
  /** Each node's position now, in layout units (or the units of the given positions). */
  positions(): Map<string, Point3>;
  /** The camera; `lowered`: how far below the stage's middle the view's middle sits, as a share of its height (negative: above). */
  camera(): { position: Point3; target: Point3; lowered: number };
  /** Frame every node, as the Fit button does. */
  fit(): void;
  /** What the drawing chose for the graph's density: its edge alpha, tint, node scale, fog and more. */
  drawing(): Drawing;
}

export interface GraphView3DProps {
  /** The graph's nodes. Null or absent: nothing to show yet (`notes.empty`); none: `notes.noGraph`. */
  nodes?: NodeInput[] | null;
  /** Its relationships; one whose ends aren't both among the nodes is left out. Give `id` when edges carry a selection, as in GraphView. */
  edges?: EdgeInput[] | null;
  /** Shown in place of the graph while there is one, such as an app's running or error note. */
  placeholder?: ReactNode;
  /** The texts of the view's own notes; each one left out keeps the default (`VIEW_NOTES`). */
  notes?: Partial<ViewNotes>;
  /** Where each node goes (a vector space's PCA, say): used as given, without a layout. Default: kosmeo's `layout`. */
  positions?: Map<string, Point3>;
  /**
   * As GraphView's: where each node is (`locationOf`, or a function of the app's own). Longitudes and latitudes are drawn
   * on a globe, with heights to scale and relationships over the ground; the nodes without a location are laid out
   * above it with `layout` where it holds located nodes still ("classic", "multilevel" and "stress"; `LOCATED_LAYOUTS`), else
   * with "classic" and a note (`notes.locatedLayout`), and `hide` is not read. Not read with `positions`.
   */
  positionOf?: PositionOf;
  /** The selected node. Leave it undefined to let the view keep its own selection. */
  selectedId?: string | null;
  /** A tap on a node selects it; a tap on the empty space clears the selection (null). */
  onSelect?(id: string | null): void;
  /** As GraphView's: the nodes selected beside `selectedId`. Leave it undefined to let the view keep its own. */
  selectedIds?: string[];
  /**
   * As GraphView's: Shift+click (Ctrl+click, or Cmd+click on macOS) or Shift+Enter on a node adds it to the selected
   * nodes or takes it out; `by` is always "click" (box and lasso select are the 2D view's), and `edges` the relationships
   * between the selected nodes. A click still selects one node through `onSelect`; clear `selectedIds` there.
   */
  onSelectMany?(ids: string[], by: "click", edges: (string | [string, string])[]): void;
  /**
   * As GraphView's: the path between nodes selected one by one, the shortest through them in selection order, is lit
   * and the rest fades, with a badge on each selected node and the hops in the note; P and Shift+P walk it. `directed`
   * follows relationships from source to target only; default false.
   */
  directed?: boolean;
  /** As GraphView's: with it, the path's note offers "Find in the database". */
  onFindPath?(request: FindPathRequest): Promise<FindPathAnswer>;
  /** Draw the relationships (default true). */
  showEdges?: boolean;
  /** With it, an Edges switch in the tools turns the edges on and off (`showEdges` stays the app's). */
  onShowEdgesChange?(on: boolean): void;
  /** Caption each node, up to 300 nodes (default true). */
  showLabels?: boolean;
  /** With it, a Labels switch in the tools turns the captions on and off (`showLabels` stays the app's). */
  onShowLabelsChange?(on: boolean): void;
  /**
   * Controls of the app's own, such as a search field or a layout choice: a float at the top right, which moves under
   * the view switch on a stage up to 600px wide.
   */
  tools?: ReactNode;
  /**
   * A short status of the app's own, such as how to finish a connect: a polite float at the top centre, under the view
   * switch. Screen readers announce a change to it; one there when the view mounts is read only when reached.
   */
  note?: ReactNode;
  /** Called once the renderer is up and the nodes have their first positions. */
  onReady?(api: GraphView3DApi): void;
  /**
   * A kosmeo 3D name (ball, orbit, stack, cone, onion, bubble or islands), or any of its twelve 2D presets (classic,
   * kosmeo, stress, multilevel, springs, focus, layered, tree, radial, balloon, grouped, circle): kosmeo lays the graph
   * out in 3D, in its worker. One the installed kosmeo refuses (a name it hasn't built yet, a preset with no 3D form, a graph too large)
   * is said to `onLayoutFallback`, and classic lays the graph out instead; where kosmeo refuses classic too, the view
   * shows its reason. Default: "classic", as in 2D. Read when a layout starts.
   */
  layout?: string;
  /**
   * kosmeo's layout time limit, in ms (default 30,000): at it kosmeo finishes the run early, with a clean, finished
   * layout, and `drawing().stopped` says how far it got. 0 or null: no limit. Read when a layout starts.
   */
  layoutCapMs?: number | null;
  /**
   * The relationships' opacity: "auto" (default) fades them as they crowd the screen (down to 0.05, measured again
   * after a camera move), "off" draws them whole, a number sets it. The selected node's relationships stay whole.
   */
  edgeAlpha?: DensityLook["edgeAlpha"];
  /** "auto" (default, with 2 categories or more): a relationship inside one category takes its colour, half mixed into the grey. */
  edgeTint?: DensityLook["edgeTint"];
  /** The spheres' size: "auto" (default) grows them, by half at most, where the layout spreads them apart; "off" or a factor. */
  nodeScale?: DensityLook["nodeScale"];
  /** The relationships while the camera moves: "auto" (default) hides them above 20,000, or "show" or "hide". */
  edgesOnMove?: DensityLook["edgesOnMove"];
  /** Fog in the background colour, so the far side of the graph reads as behind: "auto" (default, on) or "off". */
  depthCue?: DensityLook["depthCue"];
  /**
   * A node or relationship type kosmeo lays behind the rest, drawn faint: "auto" lets kosmeo pick the type that takes
   * out the most nodes and relationships; a list hides several; null (default) draws one layer. Selecting a node draws
   * its neighbours whole. Needs a kosmeo `layout`; a change lays the graph out again from the start.
   */
  hide?: HideChoice | null;
  /** What `hide` did, each time kosmeo has laid the graph out with it: every type behind, and the first of them, or null when none was. */
  onHideResult?(result: { hidden: HiddenType | null; hiddenTypes: HiddenType[] }): void;
  /** kosmeo refused `layout`: its message, and for a KosmeoError its code (NotImplemented, TooLarge, …) and detail. */
  onLayoutFallback?(fallback: { preset: string; error: string; code?: string; detail?: unknown }): void;
  /** The localStorage key that remembers the fly help was seen, so it opens on the first press only. Default "kosmeo-view-fly-help". */
  flyHelpKey?: string;
  /** As GraphView's: one line at the stage's foot on how kosmeo laid the graph out. None with `positions`, which run no layout. */
  meter?: boolean;
}

/** Fly mode's help: the Fly button's tooltip, and once, the popover its first press opens. */
export const FLY_HELP = "Fly: arrows move, Shift faster, mouse looks, Esc to leave";
/** The arrow keys in fly mode. */
const FLY_KEYS: Record<string, keyof FlyKeys> = { ArrowUp: "forward", ArrowDown: "back", ArrowLeft: "left", ArrowRight: "right" };

// Where storage is refused (a sandboxed frame), the help opens on every switch-on
function seenFlyHelp(key: string): boolean {
  try {
    return localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}
function rememberFlyHelp(key: string): void {
  try {
    localStorage.setItem(key, "1");
  } catch {
    // Not kept
  }
}

/** The Fly toggle: its help on hover and focus, and once, the first time it is switched on, as a popover. */
function FlyToggle({ flying, onFlyingChange, helpKey }: { flying: boolean; onFlyingChange(on: boolean): void; helpKey: string }) {
  const [help] = useState(() => createPopoverController());
  const button = useRef<HTMLSpanElement>(null);
  return (
    <span ref={button} className="gu-graph3d-fly-anchor">
      <Tooltip content={FLY_HELP}>
        <Toggle
          className="gu-float gu-graph3d-fly"
          pressed={flying}
          onPressedChange={(on) => {
            onFlyingChange(on);
            if (on && !seenFlyHelp(helpKey)) void help.open({ anchor: button.current ?? undefined }).then(() => rememberFlyHelp(helpKey));
          }}
        >
          Fly
        </Toggle>
      </Tooltip>
      {/* Non-modal and focus-free: focus stays where it is, and a press anywhere else or Escape dismisses it */}
      <Popover controller={help} modal={false}>
        <PopoverContent className="gu-root gu-tooltip" side="top" sideOffset={6} initialFocus="none" finalFocus="none">
          {/* The help is its own title: it names the popover, which has no trigger to take a name from */}
          <PopoverTitle render={<span />}>{FLY_HELP}</PopoverTitle>
        </PopoverContent>
      </Popover>
    </span>
  );
}

const ARROWS: Record<string, Direction> = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" };
/** A keyboard orbit step, in radians. */
const ORBIT_STEP = Math.PI / 12;
const ZOOM_STEP = 0.8;

/** The graph's nodes as the scene draws them: captions, sizes and ring colours from the 2D model and styles. */
function sceneNodes(graph: ReturnType<typeof buildGraph>): SceneNode[] {
  // Spheres at the style's size: the 2D size of a diamond is drawn larger, to its tips
  return graph.mapNodes((id, attrs) => ({ id, label: attrs.label, size: styleSize(attrs.shape ?? "circle", attrs.size), color: attrs.color }));
}

/**
 * kosmeo's layers as the scene draws them: a node behind at its opacity; an edge on its own lower layer, or touching a
 * node behind, at the fainter of its ends (an end in front counting as LOWER_OPACITY), as the 2.5D view does; and the
 * derived relationships, solid and light.
 */
function faintOf(layers: LayerData, ids: string[], edges: [string, string][]): Faint {
  const at = new Map(ids.map((id, i) => [id, i]));
  const nodes = Float32Array.from(ids, (_, i) => ((layers.layer[i] ?? 0) < 0 ? (layers.opacity[i] ?? LOWER_OPACITY) : 1));
  const faint = Float32Array.from(edges, ([s, t], k) => {
    const ends = [at.get(s)!, at.get(t)!];
    const own = layers.edgeLayer?.[k];
    const low = own !== undefined ? own < 0 : ends.some((i) => nodes[i] < 1);
    return low ? Math.min(...ends.map((i) => (nodes[i] < 1 ? nodes[i] : LOWER_OPACITY))) : 1;
  });
  return { nodes, edges: faint, derived: layers.derived };
}

function Canvas3D({
  result,
  positions,
  positionOf,
  edges: edgesIn,
  selectedId,
  onSelect,
  selectedIds,
  onSelectMany,
  directed = false,
  onFindPath,
  showEdges = true,
  showLabels = true,
  onReady,
  onShowEdgesChange,
  onShowLabelsChange,
  tools,
  note,
  layout,
  layoutCapMs,
  hide: hideAsked = null,
  onHideResult,
  onLayoutFallback,
  edgeAlpha,
  edgeTint,
  nodeScale,
  edgesOnMove,
  depthCue,
  texts,
  flyHelpKey = "kosmeo-view-fly-help",
  meter = false,
}: GraphView3DProps & { result: GraphData; texts: ViewNotes }) {
  const { palette, shapes } = useTheme();
  const { registry, version, assignFrom, styles, categoryOf, caption } = useCategories();
  const graph = useMemo(() => buildGraph(result, categoryOf, caption), [result]); // eslint-disable-line react-hooks/exhaustive-deps -- a new categoryOf categorises this graph again (below), it is not a new graph
  useMemo(() => categorise(graph, result, categoryOf), [graph, result, categoryOf]);
  const mapped = positionOf !== undefined && positions === undefined;
  const places = useMemo(
    () => (mapped ? placeInSpace(result, positionOf, graph.order, autoLinkDistance(graph.order)) : null),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- read with a new graph, as in 2D, so an inline function does not lay it out each render
    [graph, mapped],
  );
  // Located nodes: the others laid out around them with the layout where it holds them still, else classic and a note
  const preset = places ? locatedLayout(layout ?? "classic", "3d") : layout;
  const aroundNote = places && places.at.size < graph.order && layout !== undefined && preset !== layout ? texts.locatedLayout(threeDName(layout)) : null;
  const stageRef = useRef<HTMLDivElement>(null);
  const labelsRef = useRef<HTMLDivElement>(null);
  const sceneRef = useRef<Scene3D | null>(null);
  // Why the renderer is not there: three.js did not load, or WebGL did not start
  const [failed, setFailed] = useState<"load" | "webgl" | null>(null);
  // three.js, WebGL and the layout worker wait until the stage has a size: a view mounted in a hidden tab costs nothing
  const [sized, setSized] = useState(false);
  // On the page yet flat (its container gives it no height): the scene waits for a size, and a note says why, as in 2D
  const [flat, setFlat] = useState(false);
  const warnedFlat = useRef(false);
  useLayoutEffect(() => {
    const stage = stageRef.current;
    if (sized || !stage) return;
    // Without ResizeObserver there is no telling when a hidden stage shows: start at once
    if (typeof ResizeObserver !== "function" || (stage.clientWidth > 0 && stage.clientHeight > 0)) return setSized(true);
    // A collapsed tab or a hidden page waits in silence; a stage that is shown, as wide as its container and 0 high is
    // an app's container without a height. Checked on mount and again when a hidden view shows. Without
    // checkVisibility, a stage under `display: none` has no client rects
    const checkFlat = () => {
      const shown = stage.checkVisibility?.() ?? stage.getClientRects().length > 0;
      if (!shown || stage.clientWidth === 0 || stage.clientHeight > 0) return;
      setFlat(true);
      if (!warnedFlat.current) {
        warnedFlat.current = true;
        console.warn("kosmeo-view: the 3D graph view has no height, so it waits: give its container a height");
      }
    };
    checkFlat();
    const watch = new ResizeObserver(() => {
      if (stage.clientWidth > 0 && stage.clientHeight > 0) {
        setFlat(false);
        setSized(true);
      } else checkFlat();
    });
    watch.observe(stage);
    return () => watch.disconnect();
  }, [sized]);
  // The layout state belongs to one graph: a new result starts from "idle"
  const [layoutOf, setLayoutOf] = useState<{ graph: typeof graph | null; state: "running" | "done" }>({ graph: null, state: "running" });
  const state = layoutOf.graph === graph ? layoutOf.state : "idle";
  // How the run on show went, set as its final positions are drawn and cleared when another starts
  const [ran, setRan] = useState<LayoutRan | null>(null);
  const [own, setOwn] = useState<{ graph: typeof graph | null; id: string | null; many: readonly string[] }>({ graph: null, id: null, many: [] });
  const selected = selectedId !== undefined ? selectedId : own.graph === graph ? own.id : null;
  const many = selectedIds ?? (own.graph === graph ? own.many : []);
  // The path between nodes selected one by one, in selection order (the single selected node last), as in 2D
  const picked = [...new Set([...many, ...(selected !== null && graph.hasNode(selected) ? [selected] : [])])];
  const resultNode = useMemo(() => new Map(result.nodes.map((n) => [n.id, n])), [result]);
  const nameOf = (id: string) => {
    const node = resultNode.get(id);
    return node ? caption(node) : id;
  };
  const present = picked.every((id) => graph.hasNode(id));
  const { match, walk, badges, note: pathNote, askButton } = usePath({ searched: result, picked, directed, present, onFindPath, nameOf, texts });
  const badgesRef = useRef<HTMLDivElement>(null);
  // The match's relationships as places among the scene's (graph order)
  const edgeAt = useMemo(() => new Map(graph.edges().map((id, j) => [id, j])), [graph]);
  const lit = useMemo(() => match && { nodes: match.nodes, edges: match.edges.flatMap((id) => edgeAt.get(id) ?? []) }, [match, edgeAt]);
  const badgesKey = JSON.stringify(badges);
  // The keyboard cursor belongs to one graph and is drawn and said only while the stage has focus, as in 2D: after a
  // press that took focus out of a text field, from the first key the stage takes
  const [cursorOf, setCursorOf] = useState<{ graph: typeof graph; id: string } | null>(null);
  const [focused, setFocused] = useState<false | "key" | "press">(false);
  const cursor = cursorOf?.graph === graph ? cursorOf.id : null;
  const drawnCursor = focused === "key" ? cursor : null;
  const ids = useMemo(() => graph.nodes(), [graph]);
  const cursorNode = useMemo(() => (drawnCursor === null ? undefined : result.nodes.find((n) => n.id === drawnCursor)), [result, drawnCursor]);
  const announcement = cursorNode ? `${caption(cursorNode)}, ${categoryOf(cursorNode) ?? "no label"}, ${ids.indexOf(cursorNode.id) + 1} of ${ids.length}` : "";
  // Fly mode, kept across results: a new scene starts in it
  const [flying, setFlying] = useState(false);
  // kosmeo refused the layout and classic drew the graph: never silent, the note says so on the stage
  const [fellBack, setFellBack] = useState<{ graph: typeof graph; note: string } | null>(null);
  const fallbackNote = fellBack?.graph === graph ? fellBack.note : null;
  const viewNote = [fallbackNote, aroundNote, places?.elsewhere ? texts.elsewhere(places.elsewhere) : null].filter(Boolean).join(" ") || null;
  // kosmeo refused classic too: the view says why in place of the canvas, for this graph and layout only
  const [refused, setRefused] = useState<{ graph: typeof graph; layout: string; note: string } | null>(null);

  // What the scene reads when it starts, and the latest callbacks, so new functions from the parent never rebuild it
  const live = useRef<{ nodes: SceneNode[]; palette: Palette }>({ nodes: [], palette });
  const density = useMemo<DensityLook>(
    () => ({ edgeAlpha, edgeTint, nodeScale, edgesOnMove, depthCue }),
    [edgeAlpha, edgeTint, nodeScale, edgesOnMove, depthCue],
  );
  // A new choice lays out again; the same one from a new object does not. A preset that refuses hide lays out without it
  const hide = hideFor(preset ?? "classic", places ? null : hideAsked);
  const hideKey = hide === null ? null : JSON.stringify(hide);
  // Shift+click, Ctrl+click (Cmd+click on macOS) and Shift+Enter: a node into the selection or out of it, as in 2D
  const toggle = (id: string) => {
    const next = picked.includes(id) ? picked.filter((n) => n !== id) : [...picked, id];
    const left = graph.getAttribute("left") as Set<number>;
    setOwn({ graph, id: null, many: next });
    onSelectMany?.(
      next,
      "click",
      edgesAmong(edgesIn ?? [], next, (i) => !left.has(i)),
    );
    if (selected !== null && graph.hasNode(selected)) onSelect?.(null);
  };
  const latest = {
    onSelect,
    onSelectMany,
    toggle,
    picked,
    lit,
    onReady,
    onLayoutFallback,
    onHideResult,
    hide,
    layoutCapMs,
    positions,
    selected,
    cursor: drawnCursor,
    flying,
    density,
    fallbackNote,
    texts,
    show: { edges: showEdges, labels: showLabels },
  };
  const props = useRef(latest);
  useLayoutEffect(() => {
    props.current = latest;
  });

  // The result's categories get their slots before the first paint, as in the 2D view
  useLayoutEffect(() => assignFrom(result), [result, assignFrom]);

  // Theme, category or style change: colours, captions and sizes in place; positions and the camera stay
  useLayoutEffect(() => {
    // Spheres in every preset: a preset's shape sizes them as the 2D view sizes its node, as a label style's does
    applyStyles(graph, result, styles, caption, (category) => slotShape(shapes, registry.slot(category)));
    paintGraph(graph, registry, palette);
    live.current = { nodes: sceneNodes(graph), palette };
    sceneRef.current?.paint(live.current.nodes, palette);
    // version marks a new assignment in the registry
  }, [graph, result, styles, registry, palette, version, categoryOf, caption, shapes]);

  const pickedKey = JSON.stringify(picked);
  // eslint-disable-next-line react-hooks/exhaustive-deps -- pickedKey is picked's content
  useEffect(() => sceneRef.current?.select(picked), [pickedKey]);
  // Drawn again when the badges change too, so a new one is placed
  useEffect(() => sceneRef.current?.light(lit), [lit, badgesKey]);
  useEffect(() => sceneRef.current?.cursor(drawnCursor), [drawnCursor]);
  useEffect(() => sceneRef.current?.show({ edges: showEdges, labels: showLabels }), [showEdges, showLabels]);
  useEffect(() => sceneRef.current?.fly(flying), [flying]);
  useEffect(() => sceneRef.current?.density(density), [density]);
  useEffect(() => {
    if (positions) sceneRef.current?.setPositions(positions);
  }, [positions]);

  // The renderer and the layout: once per result
  useEffect(() => {
    const stage = stageRef.current;
    const labels = labelsRef.current;
    if (!stage || !labels || !sized) return;
    let cancelled = false;
    let scene: Scene3D | null = null;
    let run: Layout3DRun | null = null;
    // The time limit ended kosmeo's run early: how far it got
    let stoppedEarly: LayoutStopped | null = null;
    let went: LayoutRan | null = null;
    const edges = graph.mapEdges((_edge, _attrs, source, target): [string, string] => [source, target]);

    import("./scene3d.js").then(
      ({ createScene3D, startLayout3d }) => {
        if (cancelled) return;
        // Read now, not when the import started: positions given while it loaded are the ones to show
        const given = props.current.positions ?? (places?.at.size === graph.order ? places.at : undefined);
        const reducedMotion = prefersReducedMotion();
        try {
          scene = createScene3D(stage, labels, live.current.nodes, edges, {
            reducedMotion,
            given: props.current.positions,
            globe: places?.globe,
            clearance: () => clearanceOf(stage),
            floats: () => floatsOver(stage).map(({ box }) => box),
            badges: () => badgesRef.current,
            onPick: (id, event) => {
              const { onSelectMany: selectMany, toggle: add } = props.current;
              if (id !== null && selectMany && event && event.pointerType !== "touch" && addsToSelection(event)) return add(id);
              setOwn({ graph, id, many: [] });
              props.current.onSelect?.(id);
            },
          });
        } catch {
          setFailed("webgl");
          return;
        }
        const shown = scene;
        sceneRef.current = shown;
        shown.paint(live.current.nodes, live.current.palette);
        shown.select(props.current.picked);
        shown.light(props.current.lit);
        shown.cursor(props.current.cursor);
        shown.show(props.current.show);
        shown.fly(props.current.flying);
        shown.density(props.current.density);
        const api: GraphView3DApi = {
          positions: () => shown.positions(),
          camera: () => shown.camera(),
          fit: () => shown.fit(!reducedMotion),
          drawing: () => ({
            ...shown.drawing(),
            stopped: stoppedEarly,
            run: went,
            ...(props.current.fallbackNote ? { fellBack: props.current.fallbackNote } : {}),
          }),
        };
        if (given) {
          shown.setPositions(given);
          shown.fit(false);
          setLayoutOf({ graph, state: "done" });
          props.current.onReady?.(api);
          return;
        }
        // Under reduced motion only the final positions come back, so nothing moves on screen
        let first = true;
        const nodes = graph.mapNodes((id, attrs) => ({ id, size: styleSize(attrs.shape ?? "circle", attrs.size) }));
        const onRefused = (failure: { error: string; code?: string; detail?: unknown }) => {
          if (cancelled) return;
          setFellBack({ graph, note: props.current.texts.fallback3d(threeDName(preset!), failure) });
          props.current.onLayoutFallback?.({ preset: preset!, ...failure });
        };
        const onFailed = (failure: { error: string }) => {
          if (cancelled) return;
          run = null;
          shown.dispose();
          scene = null;
          sceneRef.current = null;
          setRefused({ graph, layout: `${preset}|${hideKey}`, note: props.current.texts.layout3dFailed(failure.error) });
        };
        const choice = props.current.hide;
        const hide = choice
          ? {
              choice,
              nodeTypes: graph.mapNodes((_id, attrs) => (typeof attrs.category === "string" ? attrs.category : "")),
              edgeTypes: graph.mapEdges((_edge, attrs) => (typeof attrs.relType === "string" ? attrs.relType : "")),
            }
          : undefined;
        const called = performance.now();
        run = startLayout3d(
          nodes,
          edges,
          { progress: !reducedMotion, preset, hide, places, onRefused, onFailed, capMs: props.current.layoutCapMs },
          (placed, done, end) => {
            if (cancelled) return;
            if (done) stoppedEarly = end?.stopped ?? null;
            if (done && hide) {
              const layers = end?.layers;
              if (layers) shown.faint(faintOf(layers, graph.nodes(), edges));
              props.current.onHideResult?.(hideResult(layers ?? null));
            }
            shown.setPositions(placed);
            // Framed on the first positions at once, then eased onto the final ones unless the user took the camera
            if (first || (done && !shown.moved())) shown.fit(!first);
            if (first) props.current.onReady?.(api);
            first = false;
            if (!done) return;
            setLayoutOf({ graph, state: "done" });
            // After the scene's own frame, which draws them
            if (end)
              requestAnimationFrame(() => {
                if (!cancelled) setRan((went = { ...end.ran, ms: performance.now() - called }));
              });
          },
        );
        setLayoutOf({ graph, state: "running" });
        setRan(null);
      },
      () => {
        // The chunk did not arrive (offline, a new deploy): a reload fetches it again
        if (!cancelled) setFailed("load");
      },
    );

    return () => {
      cancelled = true;
      run?.stop();
      scene?.dispose();
      sceneRef.current = null;
    };
  }, [graph, sized, preset, hideKey, places]);

  const keysId = useId();
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const scene = sceneRef.current;
    // Ctrl, Cmd and Alt chords stay the browser's: Ctrl+0, Ctrl+- and Ctrl+= zoom the page
    if (!scene || event.ctrlKey || event.metaKey || event.altKey) return;
    if (flying) {
      // Arrows move, Shift speeds up, 0 fits; + and - stay inert. Escape frees a locked pointer (the browser usually
      // does that itself, before the page sees the key), then leaves fly mode
      const key = FLY_KEYS[event.key];
      scene.flyKey("fast", event.shiftKey);
      if (key) scene.flyKey(key, true);
      else if (event.key === "0") scene.fit(!prefersReducedMotion());
      else if (event.key === "Escape") {
        if (document.pointerLockElement) document.exitPointerLock();
        else setFlying(false);
      } else return;
      event.preventDefault();
      return;
    }
    const moveTo = (id: string | null) => {
      event.preventDefault();
      if (id === null) return;
      setCursorOf({ graph, id });
      scene.reveal(id, !prefersReducedMotion());
    };
    const direction = ARROWS[event.key];
    if (direction && event.shiftKey) {
      const [azimuth, polar] = { left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] }[direction];
      scene.orbit(azimuth * ORBIT_STEP, polar * ORBIT_STEP);
      event.preventDefault();
      return;
    }
    if (direction) {
      // The first arrow starts on the selected node, else on the first one
      if (cursor === null) return moveTo(selected !== null && graph.hasNode(selected) ? selected : ids[0]);
      const points = scene.screen();
      // One behind the camera, after a turn or a zoom, comes back into view first
      return moveTo(points.has(cursor) ? nearestInDirection(cursor, points, direction) : cursor);
    }
    switch (event.key) {
      case "Home":
        return moveTo(ids[0]);
      case "End":
        return moveTo(ids[ids.length - 1]);
      case "Enter":
        if (cursor === null) return;
        if (event.shiftKey && onSelectMany) {
          toggle(cursor);
          break;
        }
        setOwn({ graph, id: cursor, many: [] });
        onSelect?.(cursor);
        break;
      // P and Shift+P walk the path between the selected nodes, node by node
      case "p":
      case "P": {
        if (walk.length === 0) return;
        const now = cursor === null ? -1 : walk.indexOf(cursor);
        return moveTo(walk[event.shiftKey ? (now <= 0 ? walk.length - 1 : now - 1) : (now + 1) % walk.length]);
      }
      case "Escape":
        if (cursor === null) return;
        setCursorOf(null);
        break;
      case "+":
      case "=":
        scene.zoom(ZOOM_STEP);
        break;
      case "-":
      case "_":
        scene.zoom(1 / ZOOM_STEP);
        break;
      case "0":
        scene.fit(!prefersReducedMotion());
        break;
      default:
        return;
    }
    event.preventDefault();
  };

  if (failed) {
    return (
      <div className="gu-graph3d" data-layout="idle">
        <ViewNote kind="note" message={failed === "load" ? texts.load3dFailed : texts.noWebgl} />
      </div>
    );
  }
  if (refused?.graph === graph && refused.layout === `${preset}|${hideKey}`) {
    return (
      <div className="gu-graph3d" data-layout="idle">
        <ViewNote kind="error" title={texts.errorTitle} message={refused.note} />
      </div>
    );
  }
  return (
    <div className="gu-graph3d" data-layout={state} data-flat={flat || undefined}>
      {flat ? <ViewNote kind="note" message={texts.noSize} /> : null}
      {/* The app's tools first in the Tab order, before the stage, at the top as they are on screen */}
      <div className="gu-graph-top">
        {onShowEdgesChange || onShowLabelsChange || isSlotContent(tools) ? (
          <div className="gu-float gu-graph-tools">
            {onShowEdgesChange ? (
              <Toggle className="gu-choice-item gu-graph3d-switch" pressed={showEdges} onPressedChange={onShowEdgesChange}>
                Edges
              </Toggle>
            ) : null}
            {onShowLabelsChange ? (
              <Toggle className="gu-choice-item gu-graph3d-switch" pressed={showLabels} onPressedChange={onShowLabelsChange}>
                Labels
              </Toggle>
            ) : null}
            {tools}
          </div>
        ) : null}
        {/* Mounted from the start: a live region born with its text can go unannounced */}
        <div className="gu-graph-note" role="status">
          {isSlotContent(note) || viewNote ? (
            <p className="gu-float">
              {viewNote}
              {viewNote && isSlotContent(note) ? " " : null}
              {isSlotContent(note) ? note : null}
            </p>
          ) : null}
          {pathNote}
        </div>
        {askButton}
      </div>
      <div
        ref={stageRef}
        className="gu-graph3d-stage"
        role="region"
        aria-label="3D graph"
        aria-roledescription="graph"
        aria-describedby={keysId}
        tabIndex={0}
        // A press out of a text field or editor takes focus here, as in 2D, with no ring (graph3d.css) until a key the
        // stage takes; elsewhere a press focuses the stage as the browser does
        data-pointer={focused === "press" || undefined}
        onPointerDownCapture={() => {
          if (!isEditableTarget(document.activeElement)) return;
          stageRef.current?.focus({ preventScroll: true });
          setFocused("press");
        }}
        onKeyDown={(event) => {
          const taken = event.defaultPrevented;
          onKeyDown(event);
          if (!taken && event.defaultPrevented) setFocused("key");
        }}
        onFocus={() => setFocused("key")}
        onKeyUp={(event) => {
          const key = FLY_KEYS[event.key];
          sceneRef.current?.flyKey("fast", event.shiftKey);
          if (key) sceneRef.current?.flyKey(key, false);
        }}
        // Keys held when focus leaves never come up here: let them all go
        onBlur={() => {
          setFocused(false);
          sceneRef.current?.fly(flying);
        }}
      />
      {/* Read as the stage's description only, out of the reading order */}
      <ul hidden id={keysId}>
        {flying ? (
          <li>{FLY_HELP}.</li>
        ) : (
          <>
            <li>Arrow keys move between nodes.</li>
            <li>Home and End go to the first and last node.</li>
            <li>Enter selects the node.</li>
            {onSelectMany ? <li>Shift+Enter adds the node to the selection or takes it out.</li> : null}
            <li>Shift with an arrow key turns the view.</li>
            <li>Plus and minus zoom, 0 fits the graph.</li>
            <li>Escape clears the cursor.</li>
            {walk.length > 0 ? <li>P and Shift+P step along the path between the selected nodes.</li> : null}
          </>
        )}
      </ul>
      <div className="gu-sr-only" role="status" aria-label="Graph cursor">
        {announcement}
      </div>
      <div ref={labelsRef} className="gu-graph3d-labels" aria-hidden="true" />
      {/* The path's badges, each over its selected node, placed by the scene on each frame; under the floats */}
      {badges.length > 0 ? (
        <div className="gu-graph-badges" ref={badgesRef} aria-hidden="true">
          {badges.map((badge) => (
            <span key={badge.id} className="gu-graph-badge" data-node={badge.id} hidden>
              {badge.text}
            </span>
          ))}
        </div>
      ) : null}
      {meter && !positions ? <Meter run={ran} text={texts.meter} /> : null}
      <div className="gu-graph3d-controls">
        <FlyToggle
          helpKey={flyHelpKey}
          flying={flying}
          onFlyingChange={(on) => {
            setFlying(on);
            // Switched on, the keys go to the canvas at once, with its focus ring (focusVisible: also after a click);
            // switched off, focus stays where it is
            if (on) stageRef.current?.focus({ focusVisible: true } as FocusOptions);
          }}
        />
        <button type="button" className="gu-float gu-graph3d-fit" onClick={() => sceneRef.current?.fit(!prefersReducedMotion())}>
          Fit
        </button>
      </div>
    </div>
  );
}

/**
 * What lies over the stage, with a gap: how far down the floats along its top reach (the app's tools and note, and the
 * view switch an app lays over the stage beside the view; 0 with none over the top half), and Fly, Fit and the meter.
 */
function clearanceOf(stage: HTMLElement): Clearance {
  const floats = floatsOver(stage);
  const tops = floats.filter(({ box, foot }) => !foot && box.top < stage.clientHeight / 2);
  const feet = floats.filter(({ foot }) => foot).map(({ box }) => ({ left: box.left - 8, top: box.top - 8, right: box.right + 8 }));
  return { top: Math.max(0, ...tops.map(({ box }) => box.bottom + 8)), feet };
}

/** The floats over the stage, in its pixels: the tools, the note and the view switch, and at its foot Fly, Fit and the meter. */
function floatsOver(stage: HTMLElement): { box: Rect; foot: boolean }[] {
  const root = stage.parentElement;
  const at = stage.getBoundingClientRect();
  return [
    ...(root?.querySelectorAll<HTMLElement>(".gu-graph-tools, .gu-graph-note > .gu-float, .gu-graph-path-ask, .gu-graph3d-controls, .gu-graph-meter") ?? []),
    ...(root?.parentElement?.querySelectorAll<HTMLElement>(".gu-view-switch") ?? []),
  ].flatMap((float) => {
    const b = float.getBoundingClientRect();
    if (b.width === 0 || b.bottom <= at.top || b.top >= at.bottom || b.right <= at.left || b.left >= at.right) return [];
    const box = { left: b.left - at.left, top: b.top - at.top, right: b.right - at.left, bottom: b.bottom - at.top };
    return [{ box, foot: float.matches(".gu-graph3d-controls, .gu-graph-meter") }];
  });
}

/**
 * The result graph in 3D (three.js, WebGL): spheres in the 2D view's colours and ink look, laid out by kosmeo in its
 * worker (classic unless `layout` says otherwise), or placed where `positions` says. It loads three.js and starts WebGL and the layout once its box has
 * a size, so a view in a hidden tab costs nothing until the tab shows. Drag orbits, the wheel zooms, Fit frames the graph, and the node
 * under the mouse says its name. Shift+click adds a node to the selection, and the path between nodes selected one by one is lit, as in
 * 2D. On the focused canvas the keys are the 2D view's: the arrows step to the nearest node that way, Home and End to the first and last,
 * Enter selects (Shift+Enter adds), P and Shift+P walk the path and Escape clears the cursor; Shift with an arrow turns the view, + and -
 * zoom and 0 fits. Fly switches to first-person: the arrow keys move
 * (Shift faster), the wheel moves forward and back, the mouse looks, Esc leaves. Without a graph it shows a note instead: the app's
 * `placeholder`, or its own (empty, no nodes, no WebGL, failed to load). Without a ThemeProvider or CategoryProvider
 * above, it uses the defaults: the dark theme and a registry of its own.
 */
export function GraphView3D(props: GraphView3DProps) {
  return (
    <ViewDefaults>
      <GraphView3DBody {...props} />
    </ViewDefaults>
  );
}

function GraphView3DBody(props: GraphView3DProps) {
  const { nodes, edges, placeholder } = props;
  // One graph per nodes and edges given: a new array is a new graph, the same ones the same
  const result = useMemo<GraphData | null>(() => (nodes ? graphData(nodes, edges ?? []) : null), [nodes, edges]);
  const texts = useMemo(() => viewNotes(props.notes), [props.notes]);
  // In a fragment, so a placeholder of 0 counts as a note below
  const note = isSlotContent(placeholder) ? (
    <>{placeholder}</>
  ) : !result ? (
    <ViewNote kind="note" message={texts.empty} />
  ) : result.nodes.length === 0 ? (
    <ViewNote kind="note" message={texts.noGraph} />
  ) : null;
  if (note || !result) {
    return (
      <div className="gu-graph3d" data-layout="idle">
        {note}
      </div>
    );
  }
  return <Canvas3D {...props} result={result} texts={texts} />;
}
