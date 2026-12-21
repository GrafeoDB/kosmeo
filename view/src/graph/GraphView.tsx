import type { MultiDirectedGraph } from "graphology";
import {
  useCallback,
  useEffect,
  useEffectEvent,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
  type RefObject,
  type CSSProperties,
} from "react";
import type Sigma from "sigma";
import type { Options as KosmeoOptions } from "kosmeo/wasm";
import type { CameraState } from "sigma/types";
import { Toggle } from "@ui-sdk/react/toggle";
import { useCategories, useOptionalCategories } from "../colour/CategoryProvider.js";
import type { CategoryRegistry } from "../colour/slots.js";
import type { CaptionOf } from "./display.js";
import { graphData, type EdgeInput, type GraphData, type GraphEdge, type NodeInput } from "./data.js";
import { leftOut, type GraphShown } from "./shown.js";
import { ViewNote } from "../page/ViewNote.js";
import type { FindPathAnswer, FindPathRequest } from "../path/index.js";
import { usePath } from "../path/use-path.js";
import { ViewDefaults } from "./bare.js";
import { viewNotes, type ViewNotes } from "./texts.js";
import { applyStyles, type LabelStyles } from "../style/label-style.js";
import { slotShape, type NodeShape } from "./shapes.js";
import { useTheme } from "../theme/ThemeProvider.js";
import { DARK } from "../theme/palette.js";
import type { Palette } from "../theme/types.js";
import { useViewCover } from "../page/host.js";
import { DEFAULT_CAMERA, fitBox, fitCamera, fitFrame, frameCamera, panTo, revealTarget, type BoxCaption, type FitView, type Float, type Rect } from "./fit.js";
import { PLACED_LABELS_MAX, STAGE_PADDING, textMeasure } from "./labels.js";
import { picksEdges, wireGestures, type GestureView } from "./gestures.js";
import { edgesAmong, matchesHighlight, nearestInDirection, type Direction, type GraphTarget } from "./interaction.js";
import { Legend } from "./Legend.js";
import { Meter } from "./Meter.js";
import type { LayoutRan } from "./engine-run.js";
import {
  ENGINE_WARM_PRESET,
  LAYOUT_NOTE_ABOVE,
  startEngineLayout,
  holdEngine,
  engineStart,
  type EnginePreset,
  type EngineWarm,
  type LayoutFallback,
  type LayoutOptions,
  type LayoutPlan,
  type LayoutRun,
} from "./layout.js";
import { circularLayout, givenLayout, placeFrom, randomLayout, viewBoxBounds, type LayoutName } from "./layouts.js";
import type { DensityLook, Drawing } from "./density.js";
import { buildGraph, categorise, inOtherBucket, legendEntries, paintGraph, tintsEdges, type EdgeTone, type GraphLook } from "./model.js";
import { prefersReducedMotion, ZOOM_DURATION } from "./motion.js";
import { Tooltip } from "../page/Tooltip.js";
import { isSlotContent } from "../page/slot.js";
import { isEditableTarget } from "../page/editable.js";
import { watchPresses } from "../page/press.js";
import type { Emphasis, Live, Renderer } from "./renderer.js";
import { ZoomControls } from "./ZoomControls.js";
import { hideFor, locatedLayout } from "../graph3d/names.js";
import { gridPath } from "../location/grid.js";
import { placeLocated, type Places, type PositionOf } from "../location/places.js";
import { applyLayers, choiceOf, clearLayers, hiddenTypesOf, hideResult, typesOf, type HiddenType, type HideChoice, type LayerData } from "./layers.js";

/** The canvas's description of the lower layer, for screen readers. */
export function loweredDescription(hidden: HiddenType[]): string {
  // "City, Place and Event"
  const of = (kind: "node" | "edge") => new Intl.ListFormat("en-GB").format(hidden.filter((h) => h.kind === kind).map((h) => h.type));
  const [nodes, edges] = [of("node"), of("edge")];
  return [
    nodes && `${nodes} nodes are on a lower layer, drawn faint; thin, light relationships go through them. Selecting a node brings its ${nodes} neighbours up.`,
    edges && `${edges} relationships are on a lower layer, drawn faint. Selecting a node brings its ${edges} relationships up.`,
  ]
    .filter(Boolean)
    .join(" ");
}

/** The layouts grafeo-ui runs itself; any other name is a kosmeo preset. */
const BUILT_IN_LAYOUTS = new Set<string>(["circular", "random", "given"]);

// The swap's predictions (engineStart.waitMs "auto"): kosmeo's time from its call to the final positions per edge, from
// the last run of each preset with and without hide, and a full refresh's cost per edge (5.5 µs until one is measured: at
// 9,001 nodes and 36,004 edges, about 200 ms with the renderer's edge style cache). Until a preset has run in this session, classic's measured rate stands in
// (9,001 nodes, 36,004 edges, production: 680 to 690 ms, 880 to 920 with hide); the others have none, so no wait.
// shortcut: a prior per preset, until kosmeo reports how far a run is with each progress message
const engineRate = new Map<string, number>([
  ["classic|", 0.019],
  ["classic|hide", 0.025],
]);
let refreshRate = 0.0055;

/** How the renderer met the last early kosmeo run: waited this many ms for it, or took the graph in at once, and why. */
export let lastSwap: { waited: number; first: boolean } | { swapped: string } | null = null;

/**
 * How long the renderer waits for an early kosmeo run before it takes the graph in. A number is a fixed budget; "auto"
 * waits for kosmeo's predicted remaining time (from its last run's time per edge for this preset), plus a margin, when
 * that is under a full refresh's predicted cost, and not at all without a run to predict from.
 */
export function swapBudget(waitMs: "auto" | number, ratePerEdge: number | undefined, elapsed: number, edges: number): { wait: number } | { swapped: string } {
  if (typeof waitMs === "number") return waitMs > 0 ? { wait: waitMs } : { swapped: "no wait set" };
  if (ratePerEdge === undefined) return { swapped: "no earlier run to predict from" };
  const remaining = ratePerEdge * edges - elapsed;
  const refresh = refreshRate * edges;
  if (remaining > refresh) return { swapped: `kosmeo ${Math.round(remaining)} ms to go, a refresh ${Math.round(refresh)} ms` };
  return { wait: Math.max(0, remaining) * 1.25 + 50 };
}

/** What `onReady` hands out: the graph model and its renderer, for tooling and end-to-end tests. */
export interface GraphViewApi {
  graph: MultiDirectedGraph;
  sigma: Sigma;
  /**
   * The graph canvas (a group named "Graph canvas", in the Tab order), for a popover's or menu's `returnFocus`. A
   * press on the graph focuses it only out of a text field or editor (`isEditableTarget`), so an app's keys stop typing
   * there, with no ring or cursor until a key it takes; elsewhere focus stays where the user left it. With focus, the
   * arrow keys move a keyboard cursor between nodes (Home and End: the first and last in the result order), R and
   * Shift+R step it through the cursor node's relationships (in the result order) and back, Enter selects the cursor
   * node or relationship, Shift+F10 or the menu key opens `onContextMenu` for it, and Escape goes back from a
   * relationship to its node, then clears the cursor. A cursor node off screen or under a floating control pans into
   * view at the same zoom.
   */
  focusTarget(): HTMLElement;
  /**
   * Releases a pin the view keeps itself (without `pinnedIds`): the node takes part in the next layout again. A node
   * pinned through `pinnedIds` is the app's to release.
   */
  unpin(id: string): void;
  /** Where a node is drawn, in window pixels; null for a node this graph does not have, or a stage without a size. */
  screenOf(id: string): { x: number; y: number } | null;
  /**
   * "running" while the layout moves the nodes, "held" while it runs hidden behind the layout note, then "done". After
   * this graph's view went (a new result or unmount) it keeps the last state.
   */
  layoutState(): "running" | "held" | "done";
  /**
   * Settles once the layout is done, the camera has been fitted (on a stage with a size), nothing moves it any more
   * and the density pass has drawn. It is read each frame, so in a page out of view it waits until the page shows.
   * When this graph's view goes (a new result or unmount) it rejects at once with an Error named "GraphViewGone".
   */
  settled(): Promise<void>;
  /** What the drawing chose for the graph's density (the look's density fields): its edge alpha, tint, node scale and more. */
  drawing(): Drawing;
  /** Frame every node shown, as the Fit button does: eased, or at once under reduced motion. */
  fit(): void;
}

/**
 * What `onReady` hands out, with what the package keeps to itself.
 * @internal Not part of the public API: the demo and the tests use it.
 */
export interface InternalGraphViewApi extends GraphViewApi {
  /**
   * Shows a layout's 2.5D layers for this graph (`hide`), as kosmeo returns them: each node's layer and opacity, the
   * derived relationships and the hidden type; null takes them off. Read only while `hide` is set. Once kosmeo lays
   * out with `hide`, the view shows them itself; until then this is the way in for the demo and the tests.
   * @internal
   */
  showLayers(data: LayerData | null): void;
}

/** kosmeo's layout options (its `Options`), each optional: the settings, not the methods. */
export type LayoutEngineOptions = {
  [K in keyof KosmeoOptions as KosmeoOptions[K] extends (...args: never[]) => unknown ? never : K]?: KosmeoOptions[K];
};

export interface GraphViewProps {
  /** The graph's nodes. Null or absent: nothing to show yet (`notes.empty`); none: `notes.noGraph`. */
  nodes?: NodeInput[] | null;
  /**
   * Its relationships; one whose ends aren't both among the nodes is left out. An edge without an `id` is named by its
   * ends and its place in the list, so a selection on it moves when the list is reordered: give `id` when edges carry
   * a selection or other state.
   */
  edges?: EdgeInput[] | null;
  /**
   * Shown in place of the graph while there is one, such as an app's running or error note: the view keeps its
   * renderer, pins and camera for the next graph. False, null or absent: the graph shows.
   */
  placeholder?: ReactNode;
  /** The texts of the view's own notes; each one left out keeps the default (`VIEW_NOTES`). */
  notes?: Partial<ViewNotes>;
  /**
   * The selected node, or relationship (an id the graph has as an edge, not as a node). Leave it undefined to let the
   * view keep its own selection.
   */
  selectedId?: string | null;
  /**
   * A click on a node selects it, and so does a click or a tap on a relationship (its edge id: keep node and edge ids
   * apart, as with an `e:` prefix); a click on the empty stage clears the selection (null). A node drawn over a
   * relationship takes the click. Given, relationships report pointer events, which costs a picking pass per frame.
   */
  onSelect?(id: string | null): void;
  /**
   * The layout time limit, in ms (default 30,000): at it kosmeo finishes the run early, with a clean, finished layout,
   * and `drawing().stopped` says how far it got. 0 or null: no limit.
   */
  layoutCapMs?: number | null;
  /**
   * Called with each result's graph and the renderer once they are up, and with null when they go. A mounted view
   * keeps one renderer (the same `sigma`, with one WebGL context) for every result, so tell results apart by `graph`.
   * A listener added to that `sigma` stays bound for the next results: remove it on `onReady(null)`.
   */
  onReady?(api: GraphViewApi | null): void;
  /**
   * A box selection: the nodes inside the rectangle dragged on the stage, `[]` for a box around none (nothing
   * selected); and Shift+click (Ctrl+click, or Cmd+click on macOS) on a node, which adds it to the selected nodes
   * (`selectedIds` and the selected node) or takes it out. Given, the view shows the Box and Lasso select toggles. A click still
   * selects one node through `onSelect`; clear `selectedIds` there. `by` is "click" for nodes picked one by one, which
   * draw a path, "box" for a box selection and "lasso" for a lasso, also after Shift+clicks added to them. `edges`: the relationships drawn
   * between the selected nodes (both ends selected, not hidden by `hiddenCategories`, `shown` or `hide`), in the order
   * of `edges`, each as its `id`, or `[source, target]` for one given without an `id`.
   */
  onSelectMany?(ids: string[], by: "box" | "click" | "lasso", edges: (string | [string, string])[]): void;
  /**
   * The path between nodes selected one by one (a click, then Shift+click, Ctrl+click or Shift+Enter): with two or more, the
   * shortest path through them in selection order is lit and the rest fades, with a badge on each selected node ("start"
   * on the first, the hops of its leg on the others) and the hops in the note; P and Shift+P walk it. A box or lasso
   * selection draws none, and an app's `match` is lit in its place. `directed` follows relationships from source to target only;
   * default false (a hop is a hop). Picking several nodes needs `onSelectMany`.
   */
  directed?: boolean;
  /**
   * With it, the path's note offers "Find in the database": pressed, the view asks the app for the full shortest path,
   * leg by leg, and shows it pending. The app merges what it finds into the graph it passes (`mergeGraph`) and resolves
   * with null for a leg not connected at all; a rejection shows in the note. The view sends no query itself.
   */
  onFindPath?(request: FindPathRequest): Promise<FindPathAnswer>;
  /** The box-selected nodes. Leave it undefined to let the view keep its own. */
  selectedIds?: string[];
  /**
   * "box": a drag on the stage draws a selection rectangle instead of panning; Shift+drag does it in "click" too.
   * "lasso": a drag draws a free path and selects the nodes inside it (even-odd rule), and Escape cancels it. In every
   * mode a click selects one node and Shift+click adds one, the way to select without dragging.
   */
  selectionMode?: "click" | "box" | "lasso";
  /** The Box or Lasso select toggle was pressed. Leave `selectionMode` undefined to let the view keep its own mode. */
  onSelectionModeChange?(mode: "click" | "box" | "lasso"): void;
  /**
   * Pinned nodes keep their position through layouts, also those of the next results. Leave it undefined to let the
   * view keep its own: every node dropped after a drag.
   */
  pinnedIds?: string[];
  /**
   * A dragged node was dropped and is now pinned where it landed. Unpinning is up to `pinnedIds`, or without it
   * `GraphViewApi.unpin`.
   */
  onPin?(id: string): void;
  /**
   * A right-click, or a 500 ms long press on a touch screen (the click that ends it is ignored), with what it hit
   * and the point in window pixels, for a menu placed there.
   */
  onContextMenu?(target: GraphTarget, point: { x: number; y: number }): void;
  /** A double click, with what it hit. The camera does not zoom on it then. */
  onDoubleClick?(target: GraphTarget): void;
  /**
   * Nodes whose display name, a label or a property value contains this text (any case) stay lit; the rest dims, and
   * the camera frames the matches when they change (at once under reduced motion).
   */
  highlight?: string;
  /**
   * With `highlight`, the match to centre, by its place among the matches in the order of `nodes`; past either end it
   * wraps. The view pans it to the middle and says it (`notes.highlightMatch`). Leave it undefined to frame all matches.
   */
  highlightIndex?: number;
  /** The nodes `highlight` matches, in the order of `nodes`, without hidden ones: called each time they change. */
  onHighlightMatches?(ids: string[]): void;
  /** The nodes of these categories (null: the Other bucket, nodes without a label or past the colour slots) and their edges are hidden: still in the graph, with their positions. */
  hiddenCategories?: (string | null)[];
  /** Adds a hide toggle to each legend entry; called with the category (null for the Other bucket, as in `hiddenCategories`). */
  onToggleCategory?(category: string | null): void;
  /** Adds the legend's "Legend" header that folds the list; `legendFolded` is its state. */
  legendFolded?: boolean;
  onLegendFoldChange?(folded: boolean): void;
  /**
   * Adds the legend's "Legend" header without app state: the legend keeps the fold, starting folded when true (as on a
   * phone, `defaultLegendFolded={usePhone()}`). Ignored with onLegendFoldChange.
   */
  defaultLegendFolded?: boolean;
  /**
   * Caption the nodes (default true): every node up to 1,000, sigma's label grid past that. Off, only the hovered,
   * selected and cursor node show theirs, as in 3D.
   */
  showLabels?: boolean;
  /** With it, a Labels switch in the tools turns the captions on and off (`showLabels` stays the app's). */
  onShowLabelsChange?(on: boolean): void;
  /**
   * Controls of the app's own, such as a search field or a layout choice: a float at the top right, which moves under
   * the view switch on a stage up to 600px wide. Node captions and the keyboard cursor keep clear of it.
   */
  tools?: ReactNode;
  /**
   * A short status of the app's own, such as how to finish a connect: a polite float at the top centre, under the view
   * switch. Screen readers announce a change to it; one there when the view mounts is read only when reached.
   */
  note?: ReactNode;
  /**
   * While set, a hairline follows the pointer from this node; a click on another node calls `onConnect`. Escape or a
   * click on the stage cancels it (calling `onConnectCancel`, not `onConnect`), until `connectFrom` changes. That
   * Escape is taken on the window in the capture phase and marked `defaultPrevented`, so the app's own Escape
   * listeners can leave it alone.
   */
  connectFrom?: string | null;
  onConnect?(source: string, target: string): void;
  /** Escape or a click on the stage cancelled the connect: clear `connectFrom` here. */
  onConnectCancel?(): void;
  /**
   * How a result is laid out (default "classic", kosmeo's). A change lays the graph out again; pinned nodes stay.
   * kosmeo's twelve presets ("classic", "kosmeo", "stress", "multilevel", "springs", "focus", "layered", "tree",
   * "radial", "balloon", "grouped", "circle") run at any size in kosmeo's worker; where the page refuses the worker (a
   * CSP without `worker-src 'self'`), kosmeo runs on the main thread in short slices, with the same result. Any other name is sent to kosmeo too, which refuses one it
   * lacks: the view then falls back as for a refused option (classic, then a circle). An expansion, under any layout, a
   * `relayout="warm"` edit and a kosmeo layout with pins start from where the nodes are, with "classic" (the preset that
   * takes them). "given" places each node at its `position` and runs no layout (a node without one gets the seed
   * spiral's spot).
   */
  layout?: LayoutName;
  /**
   * Where each node is: `locationOf` for the first point among its properties, or a function of the app's own. Nodes
   * with a location are drawn there, on a map (Equal Earth) for longitudes and latitudes, and stay there: they can't
   * be dragged. The other nodes are laid out around them with `layout` where it holds them still ("classic",
   * "multilevel" and "stress"; `LOCATED_LAYOUTS`), else with "classic" and a note (`notes.locatedLayout`); `hide` and `viewBox` are not read. Points in two kinds of coordinate system: the kind most nodes have is drawn, the others
   * count as without a location, and a note says so. Read with a new result, and when it comes or goes.
   */
  positionOf?: PositionOf;
  /**
   * With `layout="given"`: the box the positions are in, y growing down as in an SVG `viewBox` (`x` and `y` default
   * 0). The graph then draws as an SVG with that `viewBox` does: the camera frames the whole box instead of fitting the
   * nodes, node sizes, rings and edges are box units (the home page's strokes), and every caption shows on the right,
   * 11 units high (never under 11 px) and 4 units past its node, all scaling with the box and the zoom. The box shrinks,
   * its aspect kept, where a float or a caption past the stage's edge needs the room (`viewBoxFrame` says where it
   * goes). Fit returns to the box, also for an expansion's result. A node without a `position` keeps one spot around the box's middle.
   */
  viewBox?: { x?: number; y?: number; width: number; height: number };
  /**
   * A small graph is drawn at no more than 3 pixels per layout unit (kosmeo's, the circular and random layouts'
   * pixels), centred, so 3 to 5 nodes are not stretched corner to corner; a larger graph fits the stage as before.
   * `false` stretches every graph to the stage. Given positions (`layout="given"`) are the app's own units
   * and always fit the stage or the `viewBox`. Default: true.
   */
  fitNatural?: boolean;
  /**
   * A query's match: these nodes and edges (result ids) stay lit, the match's edges at 2px in `litTone` and its
   * nodes' captions in the foreground, while every other node and edge fades to 18% opacity. List an edge's two
   * nodes with it. It is separate from `highlight` (a text search, which dims by colour): with both, the match fades
   * what it leaves out and the search still dims what it does not match, captions included. The keyboard cursor and
   * the selection never fade. Null, missing or a match of no nodes and no edges is no match; a match with the same
   * ids as before is the same match.
   */
  match?: GraphMatch | null;
  /**
   * Which nodes and edges are in, by result id or by a test on each: the rest fades as a match fades what it leaves
   * out (`outside: "fade"`, the default) or is hidden (`"hide"`). Nothing moves and nothing is laid out again. An
   * edge is in when both its ends are and it passes `edges`, when given. Null or missing: everything is in. The
   * keyboard cursor skips hidden nodes; the selection and the cursor never fade.
   */
  shown?: GraphShown | null;
  /** The colour of a match's edges: "highlight" (the link colour, default) or "spark", the home page's. */
  litTone?: "highlight" | "spark";
  /** The colour behind the graph: "background" (default) or "surface", as a card. Node fills mix over it. */
  stage?: "background" | "surface";
  /**
   * The captions' family: "mono" (default, the data type) or "sans" (the body type). Read when the view's renderer
   * starts (its first result with nodes); a later change needs a new `key`.
   */
  labelFont?: "mono" | "sans";
  /**
   * Each relationship's tone by its type: "input" (the default for every type, 3:1 on the stage) or "edge-strong"
   * (4.5:1); the deprecated "border-strong" draws as "input". Keep it stable
   * (`useCallback`, or defined outside the component): a new function paints the graph again.
   */
  edgeTone?(type: string): EdgeTone;
  /** Arrowheads at each relationship's target (default true). */
  arrows?: boolean;
  /**
   * The relationships' opacity: "auto" (default) fades them as they crowd the screen (down to 0.12, measured again
   * after a zoom), "off" draws them whole, a number sets it. A lit, matched or selected relationship stays whole.
   */
  edgeAlpha?: DensityLook["edgeAlpha"];
  /** "auto" (default, with 2 categories or more): a relationship inside one category takes its colour, half mixed into the grey. */
  edgeTint?: DensityLook["edgeTint"];
  /** The nodes' drawn size: "auto" (default) shrinks them, to half at most, where relationships run short; "off" or a factor. */
  nodeScale?: DensityLook["nodeScale"];
  /** The relationships while the camera moves: "auto" (default) hides them above 20,000, or "show" or "hide". */
  edgesOnMove?: DensityLook["edgesOnMove"];
  /**
   * Read with a new result (an expansion): the nodes already shown keep their position, and the new ones start on a
   * ring around this node, and kosmeo lays out only them, the shown ones pinned.
   */
  anchorId?: string | null;
  /**
   * Read with a new result. "none" shows it without a layout (an edit): the nodes already shown keep their position,
   * a new one goes to its `position` or next to its first neighbour, and the camera and framing stay as the user left
   * them, also across a written state (such as running) in between. "warm" is an edit laid out by kosmeo's warm start
   * when `layout` is a kosmeo preset: placed as "none" places it, then the nodes may move a little (half an edge on
   * average at most), pins stay exactly and the camera stays; with any other layout it is "none". Default "auto".
   */
  relayout?: "auto" | "none" | "warm";
  /**
   * The 2.5D view: a node or relationship type on a lower layer, drawn faint under the rest, with the paths through
   * its nodes as thin, light relationships. kosmeo lays out the rest without that type, then lays it underneath. Several
   * at once as lists: `{ node: ["City", "Place"], edge: "NEAR" }`.
   * "auto" lets kosmeo pick the type that takes out the most nodes and relationships; null (default) draws one layer.
   * Only kosmeo's force presets take it (HIDE_PRESETS); any other layout lays out without it. Selecting a node raises its neighbours on the lower layer, which only then take the pointer and
   * the keyboard cursor; the camera fits the upper layer and what is raised.
   */
  hide?: HideChoice | null;
  /**
   * kosmeo's own options for a kosmeo layout, applied over the ones the view sets (the preset, the frame, the node sizes
   * and captions, the edge length, `hide` and its types), so the app's value wins for any option kosmeo has. Read when
   * a layout starts. An option the installed kosmeo lacks or refuses makes the layout fall back as a refused preset
   * does: classic with the view's own settings, then a circle, each said to `onLayoutFallback`. `device: "gpu"` where
   * there is no GPU for the layout only moves it to the CPU, with the other options kept: the result is the same.
   */
  layoutOptions?: LayoutEngineOptions;
  /**
   * With it, each lowered type in the legend gets a "Show on top" toggle, which calls this with the types left on the
   * lower layer: null when it was the last, and with "auto".
   */
  onHideChange?(hide: HideChoice | null): void;
  /**
   * What `hide` did, each time kosmeo has laid out the 2.5D view: every type on the lower layer, node types first, and
   * the first of them, or null when nothing was worth hiding (with "auto", every type takes out more than half of the
   * nodes or of the relationships), so the view draws as 2D does.
   */
  onHideResult?(result: { hidden: HiddenType | null; hiddenTypes: HiddenType[] }): void;
  /**
   * kosmeo refused the layout (a size or option the preset doesn't take): called with its message, code and detail, and
   * what laid the graph out instead, "classic" with the view's own settings (`layoutOptions` left out), or "circular"
   * when kosmeo refused that too. The view also says so on the stage.
   */
  onLayoutFallback?(fallback: LayoutFallback): void;
  /**
   * One line at the stage's foot on how kosmeo laid the graph out: the preset that drew it, GPU or CPU, the time from
   * the layout's start to the graph on screen, and "stopped early" where a limit ended it (`notes.meter` writes it).
   * Default false; `drawing().run` has the same facts either way.
   */
  meter?: boolean;
}

/** The nodes and edges a query matched, by result id, for GraphView's `match`. */
export interface GraphMatch {
  nodes: readonly string[];
  edges: readonly string[];
}

const NONE: string[] = [];
const ARROWS: Record<string, Direction> = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" };
type Point = { x: number; y: number };
/** The view as last drawn or left: the graph it showed, its framing (Sigma's bounding box) and the camera. */
type View = { graph: MultiDirectedGraph; bbox: ReturnType<Sigma["getBBox"]>; camera: CameraState };

/**
 * Eases the camera to `state`, noted in `easing` while it runs: a graph that goes mid-ease leaves this view, not the
 * frame Sigma drew last. Any later animation (a zoom, a fit, a swap) settles it.
 */
function easeTo(easing: RefObject<CameraState | null>, camera: ReturnType<Sigma["getCamera"]>, state: CameraState, duration = ZOOM_DURATION): Promise<void> {
  easing.current = state;
  return camera.animate(state, { duration }).then(() => {
    if (easing.current === state) easing.current = null;
  });
}

/** How far a zoom button zooms, Sigma's own zoomIn factor. */
const ZOOM_FACTOR = 1.5;

/** What a pending `settled()` rejects with when its view goes: an Error named "GraphViewGone". */
function viewGone(): Error {
  const error = new Error("The graph view is gone");
  error.name = "GraphViewGone";
  return error;
}

/** Whether the camera is still where it was put, give or take float noise. */
const sameCamera = (a: CameraState, b: CameraState) =>
  Math.abs(a.x - b.x) < 1e-9 && Math.abs(a.y - b.y) < 1e-9 && Math.abs(a.ratio - b.ratio) < 1e-9 && Math.abs(a.angle - b.angle) < 1e-9;

type LayoutState = "idle" | "running" | "done";

/** The captions' family from the tokens: the mono (the interface's data type) or the body family. */
function labelFamily(el: HTMLElement, font: "mono" | "sans"): string {
  const token = font === "sans" ? "--gu-font-body" : "--gu-font-mono";
  return getComputedStyle(el).getPropertyValue(token).trim() || (font === "sans" ? "sans-serif" : "monospace");
}

/** Labels are drawn into a glyph atlas once, so the font has to be loaded before the renderer starts. */
function fontReady(font: string): Promise<unknown> {
  const fonts = typeof document !== "undefined" ? document.fonts : undefined;
  return fonts ? fonts.load(font).catch(() => undefined) : Promise.resolve();
}

/**
 * The repaint path, for a theme change and a label style change: captions, sizes and colours on the same graph and
 * renderer, then the labels placed again. It never creates a Sigma, never restarts the layout and never touches
 * positions or the camera.
 */
function repaint(
  graph: MultiDirectedGraph,
  renderer: Renderer | null,
  result: GraphData,
  styles: LabelStyles,
  registry: CategoryRegistry,
  palette: Palette,
  look: GraphLook,
  caption: CaptionOf,
  shapes: readonly NodeShape[] | undefined,
): void {
  applyStyles(graph, result, styles, caption, (category) => slotShape(shapes, registry.slot(category)));
  paintGraph(graph, registry, palette, look);
  if (!renderer) return;
  renderer.sigma.refresh();
  renderer.relabel();
}

/** The graph on show, and how its first layout goes. */
interface Shown {
  result: GraphData | null;
  graph: MultiDirectedGraph | null;
  /** Whether the view had a `positionOf` for this graph. */
  mapped: boolean;
  /** The nodes drawn at their location; null when none is, or without `positionOf`. */
  places: Places | null;
  /** The nodes shown before and where they were: they stay there through the first layout. */
  kept: Map<string, Point> | null;
  /** The graph `kept` came from, whose view an update without a layout takes over. */
  from: MultiDirectedGraph | null;
  /** The graph shows as placed, without a layout. */
  still: boolean;
  /** The node an expansion grew from (`anchorId` when the result came), for kosmeo's warm start. */
  anchor: string | null;
  /** The edit asked for kosmeo's warm start (`relayout="warm"`). */
  warmEdit: boolean;
  layout: LayoutName;
  /** The `hide` the graph was laid out with, as JSON; null without one. */
  hide: string | null;
  /** The hidden type changed on a graph kosmeo laid out: a warm start that holds the visible nodes and places the hidden. */
  hideMove: boolean;
}

/**
 * The view's one renderer (one Sigma, one WebGL context) and the layer it draws in. It outlives each result and the
 * written states between them: a new result is swapped into it, so no new WebGL context compiles its programs again.
 */
interface Host {
  layer: HTMLElement;
  /** Settles once the renderer is up, with null when it could not start: no WebGL, or its chunk did not load. */
  ready: Promise<Renderer | null>;
  /** Why the renderer's chunk did not load (its error's message); undefined when it loaded. */
  loadError?: string;
  renderer: Renderer | null;
  /** The view unmounted: a renderer not built yet is never built. */
  dead: boolean;
}

const nextTask = () => new Promise((done) => setTimeout(done, 0));

/** Starts the view's renderer on the first graph it shows. */
function startHost(graph: MultiDirectedGraph, family: string, weight: string, live: RefObject<Live>): Host {
  const layer = document.createElement("div");
  layer.className = "gu-graph-layer";
  const host: Host = { layer, renderer: null, ready: Promise.resolve(null), dead: false };
  // Sigma loads on demand: without WebGL its constructor throws, and the note shows instead. On 25,000
  // edges, Sigma's WebGL start and taking in the graph each take 50 to 100 ms: the timeouts keep them in tasks of their
  // own (after a click, React runs the view's effects in the click's task)
  host.ready = Promise.all([import("./renderer.js"), fontReady(`${weight} 11px ${family}`), nextTask()]).then(
    ([{ createRenderer }]) => {
      if (host.dead) return null;
      try {
        return (host.renderer = createRenderer(graph, layer, family, live, weight));
      } catch {
        // Sigma adds its canvases before it asks for WebGL: a failed start leaves none behind
        layer.remove();
        return null;
      }
    },
    // The chunk did not load (offline, a new deploy, a bundler that broke it): its layer goes too, or each later result
    // would add another
    (error: unknown) => {
      // Sigma's module reads WebGL2RenderingContext as it loads: a browser without it has no WebGL 2, not a broken chunk
      if (typeof WebGL2RenderingContext !== "undefined") host.loadError = error instanceof Error ? error.message : String(error);
      layer.remove();
      return null;
    },
  );
  return host;
}

function GraphCanvas({
  result,
  edges: edgesIn,
  selectedId,
  onSelect,
  layoutCapMs,
  onReady,
  onSelectMany,
  selectedIds,
  directed = false,
  onFindPath,
  selectionMode,
  onSelectionModeChange,
  pinnedIds,
  onPin,
  onContextMenu,
  onDoubleClick,
  highlight,
  highlightIndex,
  onHighlightMatches,
  hiddenCategories,
  onToggleCategory,
  legendFolded,
  onLegendFoldChange,
  defaultLegendFolded,
  showLabels = true,
  onShowLabelsChange,
  tools,
  note,
  connectFrom = null,
  onConnect,
  onConnectCancel,
  pins,
  places,
  view,
  hostRef,
  liveRef,
  graph,
  kept,
  from,
  still,
  anchor,
  warmEdit,
  hideMove,
  hide = null,
  layoutOptions,
  onHideChange,
  onHideResult,
  onLayoutFallback,
  layout: layoutName = "classic",
  viewBox,
  fitNatural = true,
  match: matchIn = null,
  shown: shownIn = null,
  litTone = "highlight",
  stage = "background",
  labelFont = "mono",
  edgeTone,
  arrows = true,
  edgeAlpha,
  edgeTint,
  nodeScale,
  edgesOnMove,
  meter = false,
  texts,
  around = null,
  aroundNote = null,
}: GraphViewProps & {
  result: GraphData;
  texts: ViewNotes;
  /** With located nodes: the preset that lays the others out around them, and the note when it is not the app's layout. */
  around?: EnginePreset | null;
  aroundNote?: string | null;
  pins: Map<string, Point>;
  places: Places | null;
  view: RefObject<View | null>;
  hostRef: RefObject<Host | null>;
  liveRef: RefObject<Live>;
  graph: MultiDirectedGraph;
  kept: Map<string, Point> | null;
  from: MultiDirectedGraph | null;
  still: boolean;
  anchor: string | null;
  warmEdit: boolean;
  hideMove: boolean;
}) {
  const { palette, shapes } = useTheme();
  const { registry, version, assignFrom, styles, categoryOf, caption, relationshipCaption } = useCategories();
  // The provider's categories on the graph before anything below reads them (a new categoryOf on the same graph)
  useMemo(() => categorise(graph, result, categoryOf), [graph, result, categoryOf]);
  const stageRef = useRef<HTMLDivElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  // The renderer while it shows this canvas's graph
  const rendererRef = useRef<Renderer | null>(null);
  // The Fit button's move, for the API's fit(), which is made before it
  const fitNow = useRef(() => {});
  // Read as the renderer starts, which a change alone does not restart
  const naturalRef = useRef(fitNatural);
  useLayoutEffect(() => {
    naturalRef.current = fitNatural;
  });
  // Where an ease the view started is going, while it runs
  const easing = useRef<CameraState | null>(null);
  // The graph the renderer draws: until the effect for a new graph has run, the renderer still shows the last graph
  const rendererGraph = useRef<MultiDirectedGraph | null>(null);
  // The note shown when the renderer could not start: no WebGL, or its chunk did not load
  // What failed to start the renderer: WebGL off ("webgl"), or the chunk that did not load, with its error
  const [failed, setFailed] = useState<{ load?: string } | null>(null);
  // The layout state belongs to one graph and plan; a new result or layout starts from "idle"
  const [layoutOf, setLayoutOf] = useState<{ graph: MultiDirectedGraph | null; plan: LayoutPlan | null; state: LayoutState }>({
    graph: null,
    plan: null,
    state: "idle",
  });
  // The view's own selection belongs to one graph, like its layout state: a new result starts with none
  // `boxed`: a box or a lasso made the selection (also when the app keeps it), so it draws no path
  const [own, setOwn] = useState<{ graph: MultiDirectedGraph | null; id: string | null; many: string[]; boxed: false | "box" | "lasso" }>({
    graph: null,
    id: null,
    many: NONE,
    boxed: false,
  });
  const [ownMode, setOwnMode] = useState<"click" | "box" | "lasso">("click");
  const mode = selectionMode ?? ownMode;
  const pickMode = (next: "click" | "box" | "lasso") => {
    setOwnMode(next);
    onSelectionModeChange?.(next);
  };
  // A connect that Escape or a stage click ended stays ended until connectFrom changes
  const [ended, setEnded] = useState<string | null>(null);
  // On the page yet flat (its container gives it no height): the layout waits for a size, and a note says why
  const [flat, setFlat] = useState(false);
  const warnedFlat = useRef(false);
  const [connectOf, setConnectOf] = useState(connectFrom);
  if (connectOf !== connectFrom) {
    setConnectOf(connectFrom);
    setEnded(null);
  }
  const connecting = connectFrom !== null && connectFrom !== ended ? connectFrom : null;

  const selectedRef = useRef<string | null>(selectedId ?? null);
  const emphasisRef = useRef<Emphasis>({});
  const boxRef = useRef<HTMLDivElement>(null);
  const lassoRef = useRef<SVGPolygonElement>(null);
  const focusRef = useRef<HTMLDivElement>(null);
  const lineRef = useRef<SVGLineElement>(null);
  // The latest props the renderer and the gestures read, so a new function from the parent never rebuilds the renderer
  const latest = {
    onSelect,
    onReady,
    onSelectMany,
    onPin,
    onContextMenu,
    onDoubleClick,
    onConnect,
    onConnectCancel,
    onLayoutFallback,
    onHideResult,
    pinnedIds,
    mode,
    connecting,
    selected: selectedId !== undefined ? selectedId : own.graph === graph ? own.id : null,
    many: selectedIds ?? (own.graph === graph ? own.many : NONE),
    boxed: own.graph === graph ? own.boxed : false,
  };
  const callbacks = useRef(latest);
  // Shift+click and Shift+Enter: set by the renderer effect for its graph
  const toggleRef = useRef<(id: string) => void>(() => {});
  useLayoutEffect(() => {
    callbacks.current = latest;
  });

  const ownSelection = own.graph === graph ? own.id : null;
  const selected = selectedId !== undefined ? selectedId : ownSelection;
  const many = selectedIds ?? (own.graph === graph ? own.many : NONE);
  // The path between nodes selected one by one, in selection order (the single selected node last); none from a box
  const boxed = own.graph === graph && own.boxed;
  const picked = boxed ? NONE : [...new Set([...many, ...(selected !== null && graph.hasNode(selected) ? [selected] : [])])];
  // What `shown` leaves out, kept by its content as the match is, so a new test that leaves out the same writes nothing
  const outside = useMemo(() => {
    return shownIn ? { ...leftOut(result.nodes, result.edges, shownIn), hide: shownIn.outside === "hide" } : null;
  }, [result, shownIn]);
  const outsideKey = outside && (outside.nodes.length > 0 || outside.edges.length > 0) ? JSON.stringify(outside) : null;
  const out = useMemo(
    () => (outsideKey === null ? null : { nodes: new Set(outside!.nodes), edges: new Set(outside!.edges), hide: outside!.hide }),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- outsideKey is the content
    [outsideKey],
  );
  // The graph the path searches: the shown one, when `shown` leaves something out
  const searched = useMemo(
    () => (out === null ? result : { nodes: result.nodes.filter((n) => !out.nodes.has(n.id)), edges: result.edges.filter((e) => !out.edges.has(e.id)) }),
    [result, out],
  );
  const resultNode = useMemo(() => new Map(result.nodes.map((n) => [n.id, n])), [result]);
  const nameOf = (id: string) => {
    const node = resultNode.get(id);
    return node ? caption(node) : id;
  };
  const present = picked.every((id) => graph.hasNode(id));
  const { match: pathMatch, walk, badges, note: pathNote, askButton } = usePath({ searched, picked, directed, present, onFindPath, nameOf, texts });
  // An app's own match is lit in the path's place
  const match = matchIn ?? pathMatch;
  const lit = useMemo(
    () => (highlight ? new Set(result.nodes.filter((n) => matchesHighlight(n, highlight, caption)).map((n) => n.id)) : null),
    [result, highlight, caption],
  );
  const hiddenByCategory = useMemo(() => {
    const categories = new Set(hiddenCategories);
    const ids = new Set<string>();
    if (categories.size > 0) {
      graph.forEachNode((id, attrs) => {
        const category: string | null = attrs.category ?? null;
        const out = category === null ? categories.has(null) : categories.has(category) || (categories.has(null) && inOtherBucket(category, registry, styles));
        if (out) ids.add(id);
      });
    }
    return ids;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- version marks a new assignment in the registry, categoryOf new categories on the graph
  }, [graph, hiddenCategories, registry, styles, version, categoryOf]);
  const hidden = useMemo(() => (out?.hide ? new Set([...hiddenByCategory, ...out.nodes]) : hiddenByCategory), [hiddenByCategory, out]);
  const hiddenEdges = useMemo(() => (out?.hide ? out.edges : new Set<string>()), [out]);
  // The app's relationships drawn among these nodes, as the renderer hides them, for a multi-selection
  const between = useEffectEvent((ids: readonly string[]) => {
    // The places in `result.edges` buildGraph left out: an end that is no node, or a repeated id
    const left = graph.getAttribute("left") as Set<number>;
    return edgesAmong(edgesIn ?? [], ids, (i) => {
      const edge = result.edges[i];
      return !left.has(i) && !hidden.has(edge.source) && !hidden.has(edge.target) && !hiddenEdges.has(edge.id);
    });
  });
  // A search's matches the view shows, once each in the order of `nodes`, kept by their content as the match is
  const matches = useMemo(() => (lit ? [...lit].filter((id) => !hidden.has(id)) : NONE), [lit, hidden]);
  const matchesKey = JSON.stringify(matches);
  const matchAt =
    highlightIndex !== undefined && Number.isFinite(highlightIndex) && matches.length > 0
      ? ((Math.trunc(highlightIndex) % matches.length) + matches.length) % matches.length
      : null;
  const centredMatch = matchAt === null ? null : matches[matchAt];
  const reportMatches = useEffectEvent(() => onHighlightMatches?.(matches));
  useEffect(() => reportMatches(), [matchesKey]);
  // Kept by its content, so a new object with the same ids writes no state again; a match of nothing is no match
  const matchKey = match && (match.nodes.length > 0 || match.edges.length > 0) ? JSON.stringify([match.nodes, match.edges]) : null;
  const matched = useMemo(
    () => (matchKey === null ? null : { nodes: new Set(match!.nodes), edges: new Set(match!.edges) }),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- matchKey is the match's content
    [matchKey],
  );
  const emphasis = useMemo<Emphasis>(
    () => ({ many: new Set(many), lit, hidden, hiddenEdges, match: matched, faded: out && !out.hide ? out : null }),
    [many, lit, hidden, hiddenEdges, matched, out],
  );
  const look = useMemo<GraphLook>(
    () => ({ stage, edgeTone, arrows, litTone, edgeAlpha, edgeTint, nodeScale, edgesOnMove }),
    [stage, edgeTone, arrows, litTone, edgeAlpha, edgeTint, nodeScale, edgesOnMove],
  );
  // The box given positions are in, kept as long as its numbers are
  const boxX = viewBox?.x ?? 0;
  const boxY = viewBox?.y ?? 0;
  const boxW = viewBox?.width;
  const boxH = viewBox?.height;
  const givenBox = useMemo(() => (boxW === undefined || boxH === undefined ? null : { x: boxX, y: boxY, width: boxW, height: boxH }), [boxX, boxY, boxW, boxH]);
  // The keyboard cursor belongs to one graph and is drawn only while the canvas has focus from the keyboard (a press
  // that took focus out of a text field shows it from the first key the canvas takes); hidden nodes are skipped
  const [cursorOf, setCursorOf] = useState<{ graph: MultiDirectedGraph; id: string } | null>(null);
  const [focused, setFocused] = useState<false | "key" | "press">(false);
  // The 2.5D layers (`hide`), shown through the api's showLayers for this graph
  const [layersOf, setLayersOf] = useState<{ graph: MultiDirectedGraph; data: LayerData } | null>(null);
  const layers = hide !== null && layersOf?.graph === graph ? layersOf.data : null;
  useEffect(() => {
    if (!layers) return;
    callbacks.current.onHideResult?.(hideResult(layers));
  }, [layers]);
  // The last layout kosmeo refused for this graph, and what ran instead
  const [fallbackOf, setFallbackOf] = useState<{ graph: MultiDirectedGraph; fallback: LayoutFallback } | null>(null);
  const fellBack = fallbackOf?.graph === graph ? fallbackOf.fallback : null;
  // How the run that drew this plan went, set as it is drawn: null where kosmeo drew nothing
  const [ranOf, setRanOf] = useState<{ plan: LayoutPlan; run: LayoutRan | null } | null>(null);
  // On the lower layer (2.5D) and not raised by the selection: out of the keyboard cursor's reach, as from the pointer's
  const lowered = useMemo(() => {
    if (!layers) return new Set<string>();
    const ids = graph.nodes();
    const low = new Set(ids.filter((_id, i) => (layers.layer[i] ?? 0) < 0));
    for (const id of [...many, ...(selected !== null && graph.hasNode(selected) ? [selected] : [])]) {
      low.delete(id);
      graph.forEachNeighbor(id, (other) => void low.delete(other));
    }
    return low;
  }, [graph, layers, selected, many]);
  const reachable = useMemo(() => graph.filterNodes((id) => !hidden.has(id) && !lowered.has(id)), [graph, hidden, lowered]);
  const cursor = cursorOf?.graph === graph && reachable.includes(cursorOf.id) ? cursorOf.id : null;
  const drawnCursor = focused === "key" ? cursor : null;
  const cursorRef = useRef(drawnCursor);
  const resultEdge = useMemo(() => new Map(result.edges.map((e, i) => [e.id, { edge: e, order: i }])), [result]);
  // The cursor node's relationships the cursor can step to (both ends shown), in the result order
  const relationshipsOf = useCallback(
    (node: string) => {
      const order = (id: string) => resultEdge.get(id)?.order ?? Number.MAX_SAFE_INTEGER;
      return graph
        .edges(node)
        .filter((id) => !hidden.has(graph.source(id)) && !hidden.has(graph.target(id)) && !hiddenEdges.has(id))
        .sort((a, b) => order(a) - order(b));
    },
    [graph, hidden, hiddenEdges, resultEdge],
  );
  const relationships = useMemo(() => (cursor === null ? [] : relationshipsOf(cursor)), [cursor, relationshipsOf]);
  // R on a node with no relationships shown: the status says so until the cursor moves
  const [noneOf, setNoneOf] = useState<{ graph: MultiDirectedGraph; node: string } | null>(null);
  // The relationship of the cursor node the cursor is on; set only while the cursor stays on that node
  const [edgeCursorOf, setEdgeCursorOf] = useState<{ graph: MultiDirectedGraph; node: string; id: string } | null>(null);
  const edgeCursor = edgeCursorOf?.graph === graph && edgeCursorOf.node === cursor && relationships.includes(edgeCursorOf.id) ? edgeCursorOf.id : null;
  const drawnEdge = drawnCursor === null ? null : edgeCursor;
  const edgeCursorRef = useRef(drawnEdge);
  const edgeOf = (id: string): GraphEdge =>
    resultEdge.get(id)?.edge ?? { id, type: graph.getEdgeAttribute(id, "relType") ?? "", source: graph.source(id), target: graph.target(id), properties: {} };
  // Announced only while drawn: away from the canvas the status is empty
  const cursorNode = drawnCursor === null ? undefined : resultNode.get(drawnCursor);
  const announcement =
    drawnEdge !== null
      ? `${relationshipCaption(edgeOf(drawnEdge), (id) => resultNode.get(id))}, relationship ${relationships.indexOf(drawnEdge) + 1} of ${relationships.length}`
      : cursorNode && noneOf?.graph === graph && noneOf.node === cursorNode.id
        ? `${caption(cursorNode)} has no relationships shown.`
        : cursorNode
          ? `${caption(cursorNode)}, ${categoryOf(cursorNode) ?? "no label"}, ${reachable.indexOf(cursorNode.id) + 1} of ${reachable.length}`
          : "";
  // Run when the stage has a size again after being hidden (and on its first size): the legend's box for the labels,
  // and a fit that had to wait for a size
  const shownAgain = useRef<() => void>(() => {});
  const pendingFit = useRef(false);
  // The plan the fit has handled (fitted, restored or nothing to fit), for settled()
  const fitOf = useRef<LayoutPlan | null>(null);
  // The plan whose renderer took over the last view: no fit then
  const restored = useRef<LayoutPlan | null>(null);
  // A synchronous layout runs once per graph, layout and iteration count, also when StrictMode runs the renderer effect
  // twice; a new layout or count lays the same graph out again
  const laidOut = useRef(new WeakMap<MultiDirectedGraph, string>());
  // An expansion: nodes shown before and new ones, laid out (not an edit)
  const expanding = kept !== null && !still;
  // Any other name goes to kosmeo, whose presets grow; under any layout, kosmeo's warm start places an expansion's new
  // nodes around the shown ones, which stay where they are. Located nodes are held by the app's layout where it can
  // (`around`); an expansion of a located graph is placed as any other
  const engine = BUILT_IN_LAYOUTS.has(layoutName)
    ? expanding
      ? around !== null && from === null
        ? around
        : ENGINE_WARM_PRESET
      : null
    : (layoutName as EnginePreset);
  const arrangement: LayoutName = layoutName;
  // Read once per graph and layout: a reduced-motion change applies from the next one. A new plan object each time, so
  // the layout state starts over and the camera fits again. The engine runs only in its worker, held under reduced motion
  const plan = useMemo(
    () =>
      // An edit shows without a layout, except a warm one with kosmeo: its warm start moves the nodes a little at most
      (still && !(engine && warmEdit)) || !engine ? { iterations: 0, hold: false } : { iterations: null, hold: prefersReducedMotion() && graph.order >= 2 },
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new layout name is a new plan, also between two that run no engine
    [graph, still, warmEdit, engine, arrangement],
  );
  const layout = layoutOf.graph === graph && layoutOf.plan === plan ? layoutOf.state : "idle";
  // Read when a layout starts; a change applies from the next result
  const capMs = useRef(layoutCapMs);
  useLayoutEffect(() => {
    capMs.current = layoutCapMs;
  }, [layoutCapMs]);
  // Read when the view's renderer starts, once per mounted view
  const fontRef = useRef(labelFont);
  useLayoutEffect(() => {
    fontRef.current = labelFont;
  }, [labelFont]);
  // The result's categories get their slots before the first paint, so nodes never flash in Other
  useLayoutEffect(() => assignFrom(result), [result, assignFrom]);
  // eslint-disable-next-line react-hooks/exhaustive-deps -- version marks a new assignment in the registry, categoryOf new categories on the graph
  const entries = useMemo(() => legendEntries(graph, registry, styles, out?.nodes), [graph, registry, styles, version, categoryOf, out]);

  // The 2.5D layers: written into the graph, the derived relationships painted, the raised nodes drawn again
  useLayoutEffect(() => {
    if (layers) applyLayers(graph, layers);
    else clearLayers(graph);
    repaint(graph, rendererGraph.current === graph ? rendererRef.current : null, result, styles, registry, palette, look, caption, shapes);
    rendererRef.current?.select(selectedRef.current, emphasisRef.current);
  }, [graph, layers, result, styles, registry, palette, look, caption, shapes]);

  // Theme, category or style change: the repaint path only
  useLayoutEffect(() => {
    liveRef.current.palette = palette;
    liveRef.current.density = look;
    // A new graph is painted before its renderer starts; refreshing the last graph's renderer would be wasted (a full
    // refresh of 25,000 edges is about 80 ms)
    repaint(graph, rendererGraph.current === graph ? rendererRef.current : null, result, styles, registry, palette, look, caption, shapes);
    if (rendererGraph.current === graph) rendererRef.current?.reink();
  }, [graph, result, styles, registry, palette, version, liveRef, look, categoryOf, caption, shapes]);

  // A card opened by a press on this graph's stage gives focus back to it (AnchoredCard reads the press)
  useEffect(() => watchPresses(), []);

  useEffect(() => {
    selectedRef.current = selected;
    emphasisRef.current = emphasis;
    rendererRef.current?.select(selected, emphasis);
  }, [selected, emphasis]);

  // The cursor's node stays in view (WCAG 2.4.11): off screen, or under a floating control of the view or one laid over
  // it (such as the view switch), the camera pans it into view at the same zoom
  const reveal = useCallback(
    (id: string) => {
      const sigma = rendererRef.current?.sigma;
      const stage = stageRef.current;
      const data = sigma && graph.hasNode(id) ? sigma.getNodeDisplayData(id) : undefined;
      if (!sigma || !stage || !data) return;
      const box = stage.getBoundingClientRect();
      if (box.width === 0 || box.height === 0) return;
      const scope = rootRef.current?.parentElement ?? rootRef.current;
      const overlays: Rect[] = [...(scope?.querySelectorAll<HTMLElement>(".gu-float") ?? [])]
        .map((el) => el.getBoundingClientRect())
        .filter((r) => r.width > 0)
        .map((r) => ({ left: r.left - box.left, top: r.top - box.top, right: r.right - box.left, bottom: r.bottom - box.top }));
      const target = revealTarget(sigma.framedGraphToViewport({ x: data.x, y: data.y }), data.size, box.width, box.height, overlays);
      if (!target) return;
      const cam = sigma.getCamera();
      const toFramed = { viewportToFramed: (p: Point, cameraState: CameraState) => sigma.viewportToFramedGraph(p, { cameraState }) };
      const state = panTo(toFramed, cam.getState(), { x: data.x, y: data.y }, target);
      if (prefersReducedMotion()) cam.setState(state);
      else void easeTo(easing, cam, state);
    },
    [graph],
  );

  useEffect(() => {
    cursorRef.current = drawnCursor;
    edgeCursorRef.current = drawnEdge;
    rendererRef.current?.cursor(drawnCursor, drawnEdge);
    // shortcut: on a relationship the cursor node stays in view, not the whole relationship; reveal both ends if a far
    // end off screen turns out to matter
    if (drawnCursor !== null) reveal(drawnCursor);
  }, [drawnCursor, drawnEdge, reveal]);

  // Edge picking costs a pass per frame: on only while a handler reports edges, also one given after the start
  const edgeEvents = picksEdges({ onSelect, onContextMenu, onDoubleClick }, graph.size);
  useEffect(() => {
    rendererRef.current?.sigma.setSetting("enableEdgeEvents", edgeEvents);
  }, [edgeEvents]);

  useEffect(() => {
    if (connecting === null) return;
    const cancel = (e: KeyboardEvent) => {
      // An Escape already handled, or one for a field, menu or dialog the user is in, is not the connect's
      if (e.key !== "Escape" || e.defaultPrevented || isEditableTarget(e.target)) return;
      // Handled here, in the capture phase: an app listening for Escape in either phase sees defaultPrevented
      e.preventDefault();
      setEnded(connecting);
      callbacks.current.onConnectCancel?.();
    };
    window.addEventListener("keydown", cancel, { capture: true });
    return () => window.removeEventListener("keydown", cancel, { capture: true });
  }, [connecting]);

  /** A float's box in stage pixels, or null when it is not shown; `scope` the element it is in, the view by default. */
  const floatBox = useCallback((selector: string, scope: HTMLElement | null = rootRef.current): Rect | null => {
    const stage = stageRef.current;
    const shown = scope?.querySelector<HTMLElement>(selector)?.getBoundingClientRect();
    if (!stage || !shown || shown.width === 0) return null;
    const box = stage.getBoundingClientRect();
    return { left: shown.left - box.left, top: shown.top - box.top, right: shown.right - box.left, bottom: shown.bottom - box.top };
  }, []);
  // What a drawer covers at the stage's bottom: read by the fit and the captions, which keep clear of it
  const shellCover = useViewCover();
  /**
   * The floats captions and the fit keep clear of: the legend, the app's tools, the zoom buttons, Box and Lasso select above
   * them, the note under the tools and the view switch the app lays over the stage (beside the view, as the cursor's
   * reveal finds it).
   */
  const floats = useCallback((): Float[] => {
    const legend = floatBox(".gu-legend");
    const tools = floatBox(".gu-graph-tools");
    const zoom = floatBox(".gu-zoom");
    const boxToggle = floatBox(".gu-box-toggle");
    const lassoToggle = floatBox(".gu-lasso-toggle");
    const meter = floatBox(".gu-graph-meter");
    const note = floatBox(".gu-graph-note");
    const ask = floatBox(".gu-graph-path-ask");
    const views = floatBox(".gu-view-switch", rootRef.current?.parentElement ?? null);
    return [
      ...(legend ? [{ ...legend, edge: "bottom" as const, side: "left" as const }] : []),
      ...(meter ? [{ ...meter, edge: "bottom" as const, side: "left" as const }] : []),
      ...(tools ? [{ ...tools, edge: "top" as const, side: "right" as const }] : []),
      ...(zoom ? [{ ...zoom, edge: "bottom" as const, side: "right" as const }] : []),
      ...(boxToggle ? [{ ...boxToggle, edge: "bottom" as const, side: "right" as const }] : []),
      ...(lassoToggle ? [{ ...lassoToggle, edge: "bottom" as const, side: "right" as const }] : []),
      ...(views ? [{ ...views, edge: "top" as const, side: "left" as const }] : []),
      // Centred: the fit's cut below it is what keeps the graph clear; the side only names the cut beside it
      ...(note ? [{ ...note, edge: "top" as const, side: "right" as const }] : []),
      ...(ask ? [{ ...ask, edge: "top" as const, side: "right" as const }] : []),
    ];
  }, [floatBox]);
  // Each path badge over its node, set in the frame Sigma draws, so it moves with the node and has no motion of its own;
  // under reduced motion the badges wait out a layout that moves the nodes
  const badgesRef = useRef<HTMLDivElement>(null);
  const placeBadges = useEffectEvent(() => {
    const layer = badgesRef.current;
    const sigma = rendererRef.current?.sigma;
    const stage = stageRef.current;
    if (!layer || !sigma || !stage || rendererGraph.current !== graph) return;
    layer.hidden = layout === "running" && prefersReducedMotion();
    const box = stage.getBoundingClientRect();
    const over = floats();
    for (const badge of Array.from(layer.children) as HTMLElement[]) {
      const id = badge.dataset.node!;
      const shown = graph.hasNode(id) && !(sigma.getNodeState(id) as { isHidden?: boolean }).isHidden;
      const data = shown ? sigma.getNodeDisplayData(id) : undefined;
      badge.hidden = !data;
      if (!data) continue;
      const at = sigma.framedGraphToViewport({ x: data.x, y: data.y });
      const radius = sigma.scaleSize(data.size);
      badge.style.left = `${at.x}px`;
      badge.style.top = `${at.y - radius}px`;
      badge.removeAttribute("data-below");
      // Under a float (the note, the tools), the badge goes below its node instead
      const b = badge.getBoundingClientRect();
      const [left, top, right, bottom] = [b.left - box.left, b.top - box.top, b.right - box.left, b.bottom - box.top];
      if (over.some((f) => left < f.right && right > f.left && top < f.bottom && bottom > f.top)) {
        badge.style.top = `${at.y + radius}px`;
        badge.setAttribute("data-below", "");
      }
    }
  });
  // Placed again when they change; the captions then make room for them
  const badgesKey = JSON.stringify(badges);
  useLayoutEffect(() => {
    placeBadges();
    rendererRef.current?.relabel();
  }, [badgesKey, layout]);
  // The map's grid behind the graph, drawn in stage pixels for each frame: exact at any zoom, and of one width
  const gridRef = useRef<SVGPathElement>(null);
  const earth = places?.frame.ground === "earth" ? places.frame : null;
  const placeGrid = useEffectEvent(() => {
    const sigma = rendererRef.current?.sigma;
    if (!earth || !gridRef.current || !sigma) return;
    const { width, height } = sigma.getDimensions();
    const d = gridPath(
      earth,
      width,
      height,
      (at) => sigma.viewportToGraph(at),
      (at) => sigma.graphToViewport(at),
    );
    gridRef.current.setAttribute("d", d);
  });
  // Read when a kosmeo layout starts: the box it lays the graph out for, the stage above a drawer inside the padding
  // (not the room beside the legend: the fit keeps the graph clear of that, whatever its shape)
  const layoutFrame = useEffectEvent((stage: HTMLElement, padding: number) => fitFrame(stage.clientWidth, stage.clientHeight, shellCover, padding));
  // Read when a kosmeo layout starts too: the type it hides on a lower layer (a change of `hide` is a warm start, above),
  // and the app's own kosmeo options
  const hideNow = useEffectEvent(() => hide);
  const layersNow = useEffectEvent(() => layersOf);
  const optionsNow = useEffectEvent(() => layoutOptions ?? null);
  // The graph in the view's renderer, and its layout: once per result
  useEffect(() => {
    const stage = stageRef.current;
    if (!stage) return;
    let cancelled = false;
    let renderer: Renderer | null = null;
    let run: LayoutRun | null = null;
    let resize: ResizeObserver | null = null;
    // A kosmeo run waiting for the stage's first size (its frame is the box the graph is drawn in)
    let pendingRun: (() => void) | null = null;
    // What this graph added to the renderer, taken off again when the next one comes
    let unwire: (() => void) | null = null;
    let onFrame: (() => void) | null = null;
    // The ref itself, read at the cleanup for the ease under way then
    const eased = easing;
    // Read by the api handed out for this graph: its layout now, and whether its view went
    let layoutNow: LayoutState = "idle";
    let gone = false;
    // The settled() calls still waiting, rejected at once when the view goes
    const waiting = new Set<(error: Error) => void>();
    const setLayout = (state: LayoutState) => {
      layoutNow = state;
      setLayoutOf({ graph, plan, state });
    };
    const worker = plan.iterations === null;
    // A located node is never a pin: its place is its own
    const isPinned = (id: string) => !places?.at.has(id) && (callbacks.current.pinnedIds?.includes(id) ?? pins.has(id));
    for (const id of pins.keys()) if (!isPinned(id)) pins.delete(id);
    // Pinned nodes, and the nodes an expansion shows again, start where they were and stay there through the layout;
    // they are placed again when it stops, as it hands positions back through 32-bit floats. An edit laid out by
    // kosmeo holds its pins only: the others may move a little
    const edit = engine !== null && still && warmEdit;
    const held = new Map([...(kept && !edit ? kept : []), ...pins]);
    // kosmeo starts from these positions (an expansion, an edit, pins), the new nodes around the expanded one. An
    // expansion places only the new nodes (place "new", classic's in 2D): the shown ones stay exactly, without a pin
    // each. Located nodes under another preset that holds them are pinned instead, and that preset runs
    const holds = places !== null && engine !== null && engine !== ENGINE_WARM_PRESET;
    const warm: EngineWarm | null =
      engine && (kept || held.size > 0)
        ? {
            previous: new Map([...(kept ?? []), ...pins]),
            pinned: new Set(expanding && !holds ? pins.keys() : held.keys()),
            anchor: edit ? null : anchor,
            hideMove,
            placeNew: expanding && !holds,
            ...(holds && { holds }),
          }
        : null;
    graph.forEachNode((id, attrs) => void (attrs.fixed && !held.has(id) && graph.removeNodeAttribute(id, "fixed")));
    const placeHeld = () => {
      for (const [id, at] of held) if (graph.hasNode(id)) graph.mergeNodeAttributes(id, { ...at, fixed: true });
    };
    placeHeld();
    // Positions are worth keeping for the next result once the layout has placed them
    let placed = !worker;
    // How the run went, known on the first frame that draws its final positions
    let ran: LayoutRan | null = null;
    let ranKnown = false;
    const key = `${arrangement}:${plan.iterations}:${givenBox ? `${givenBox.x},${givenBox.y},${givenBox.width},${givenBox.height}` : ""}`;
    if (plan.iterations !== null && !still && laidOut.current.get(graph) !== key) {
      if (arrangement === "circular") circularLayout(graph);
      else if (arrangement === "random") randomLayout(graph);
      else if (arrangement === "given") givenLayout(graph, result, givenBox);
      placeHeld();
      laidOut.current.set(graph, key);
    }
    // Reduced motion on a large graph: the worker lays out behind the layout note, nothing moves on screen
    if (plan.hold) stage.style.visibility = "hidden";

    // A layout run, with or without the renderer: kosmeo needs only the graph, the stage's size and the label font
    const font = fontRef.current;
    const captionWidth = textMeasure(labelFamily(stage, font), font === "sans" ? "400" : "500");
    // Whether the last kosmeo run had hide: its result can change the layers, not only where the nodes are
    let ranHide = false;
    // Only a kosmeo layout runs (a plan without engine places the graph at once)
    const begin = (stopped: () => void, cap: number | null | undefined, options: LayoutOptions) => {
      // A run that is not early never meets the renderer's swap: no swap of a run before shows for it
      lastSwap = null;
      // An expansion with "auto" keeps the types the last run hid, so growing the graph never flips which layer is lowered
      const last = layersNow();
      const shownHide = expanding && hideNow() === "auto" && last?.graph === from ? choiceOf(hiddenTypesOf(last.data)) : hideNow();
      ranHide = shownHide !== null;
      // kosmeo's layers for this graph, put in as showLayers does
      const layers = shownHide === null ? null : { hide: shownHide, onLayers: (data: LayerData) => void (!cancelled && setLayersOf({ graph, data })) };
      const onFallback = (fallback: LayoutFallback) => {
        if (cancelled) return;
        setFallbackOf({ graph, fallback });
        callbacks.current.onLayoutFallback?.(fallback);
      };
      return startEngineLayout(
        graph,
        engine!,
        stopped,
        cap,
        { ...options, onFallback, live: true },
        captionWidth,
        layoutFrame(stage, STAGE_PADDING),
        warm,
        layers,
        optionsNow(),
      );
    };
    // The run is done: drawn as it stands, labels placed. `refresh`: the positions changed under a renderer that had the
    // graph, which Sigma takes in on its next frame, and the fit after "done" must not read the extent before them
    const finish = (created: Renderer, refresh: boolean) => {
      if (refresh && engine && !ranHide) {
        // Only x and y changed: Sigma took the moved nodes in with the write, and edges read their ends' positions on
        // the GPU, so drawing the nodes-only process it has pending is enough (9,001 nodes: 17 ms, a full refresh 150)
        created.sigma.refresh({ partialGraph: { nodes: [] } });
      } else if (refresh && (plan.hold || engine)) {
        const t0 = performance.now();
        created.sigma.refresh();
        if (graph.size >= 1000) refreshRate = (performance.now() - t0) / graph.size;
      }
      stage.style.visibility = "";
      created.placeLabels(true);
      setLayout("done");
    };
    // A kosmeo run done before the renderer took the graph: its positions are in the graph the renderer takes in
    let doneFirst = false;
    let early = false;
    let earlyAt = 0;
    let heardDone: (() => void) | null = null;
    const rateKey = `${engine}|${hideNow() === null ? "" : "hide"}`;
    const stopped = () => {
      if (cancelled) return;
      placed = true;
      placeHeld();
      // This run's time per edge, for the next one's prediction: its own, kosmeo's preset (none after a fallback)
      const timing = early ? run?.timing?.() : null;
      if (timing && timing.calledAt >= earlyAt) engineRate.set(rateKey, timing.total / Math.max(1, graph.size));
      if (renderer) finish(renderer, true);
      else doneFirst = true;
      heardDone?.();
    };
    // kosmeo starts before the renderer takes the graph (on 9,001 nodes the renderer's setup is about 0.8 s), so it steps
    // meanwhile, keeping its progress to itself: done first, the graph is drawn once, at its final positions. A stage
    // without a size yet waits for the renderer, which reports the first size. In a microtask: StrictMode's first pass
    // is gone by then, and a run stopped mid-way would end the page's engine worker
    if (worker && engine && engineStart.early && stage.clientWidth > 0 && stage.clientHeight > 0) {
      queueMicrotask(() => {
        if (cancelled) return;
        setLayout("running");
        early = true;
        earlyAt = performance.now();
        run = begin(stopped, capMs.current, { detached: plan.hold, quiet: true });
      });
    }

    // A renderer whose WebGL context was lost and not restored draws nothing: the view starts a new one, the only time
    // it builds a second Sigma
    const last = hostRef.current;
    if (last?.renderer?.lost()) {
      last.renderer.sigma.kill();
      last.layer.remove();
      hostRef.current = null;
    }
    const own = (hostRef.current ??= startHost(graph, labelFamily(stage, font), font === "sans" ? "400" : "500", liveRef));
    // The renderer keeps drawing the last graph until this one is swapped in, so a new result or an edit never shows an
    // empty stage. After a written state the stage is a new one: the layer moves in, hidden until it has drawn this
    // graph, so the last graph does not show again
    if (own.layer.parentElement !== stage) {
      stage.appendChild(own.layer);
      own.layer.style.visibility = "hidden";
    }

    const noRenderer = () => {
      if (hostRef.current === own) hostRef.current = null;
      stage.style.visibility = "";
      setFailed(own.loadError === undefined ? {} : { load: own.loadError });
    };

    const started = (created: Renderer) => {
      renderer = created;
      rendererRef.current = created;
      rendererGraph.current = graph;
      const { sigma } = created;
      setFailed(null);
      // An update shown without a layout takes over the view the graph it was placed from had, so nothing moves on
      // screen; a view of any other graph frames other positions, so the update is fitted instead
      // The view may already be handed on to this graph: StrictMode cleans up and runs this effect again, before the
      // renderer took the graph (see the cleanup)
      if (still && (view.current?.graph === from || view.current?.graph === graph)) {
        sigma.setCustomBBox(view.current.bbox);
        sigma.getCamera().setState(view.current.camera);
        restored.current = plan;
      } else if (layoutName === "given" && givenBox) {
        // Framed on the box, as an SVG with that viewBox shows it, also for an expansion's result: the camera stays
        // where swap() put it
        sigma.setCustomBBox(viewBoxBounds(givenBox));
        restored.current = plan;
      }
      // While given positions are framed in a box, the graph draws as that SVG would: sizes and captions in box units
      created.frame(layoutName === "given" && givenBox ? givenBox : null);
      created.natural(naturalRef.current && layoutName !== "given");
      // Kept outside the canvas, so it outlives a written state between two results
      let drawn = false;
      onFrame = () => {
        if (worker && placed && !ranKnown) {
          ranKnown = true;
          ran = run?.ran?.(performance.now()) ?? null;
          setRanOf({ plan, run: ran });
        }
        view.current = { graph, bbox: sigma.getCustomBBox() ?? sigma.getBBox(), camera: sigma.getCamera().getState() };
        placeBadges();
        placeGrid();
        if (!drawn) {
          drawn = true;
          own.layer.style.visibility = "";
        }
      };
      sigma.on("afterRender", onFrame);
      created.select(selectedRef.current, emphasisRef.current);
      if (cursorRef.current !== null) created.cursor(cursorRef.current, edgeCursorRef.current);
      // The single selected node joins the set and is handed over (onSelect(null)), so it can leave it again
      toggleRef.current = (id) => {
        const { selected: one, many: now } = callbacks.current;
        const single = one !== null && graph.hasNode(one) ? one : null;
        const ids = [...new Set([...now, ...(single === null ? [] : [single])])];
        const next = ids.includes(id) ? ids.filter((n) => n !== id) : [...ids, id];
        // Added to a box or lasso selection, it stays one; started from nothing, it is picked one by one
        const boxed = ids.length > 0 ? callbacks.current.boxed : false;
        setOwn({ graph, id: null, many: next, boxed });
        callbacks.current.onSelectMany?.(next, boxed || "click", between(next));
        if (single !== null) callbacks.current.onSelect?.(null);
      };
      unwire = wireGestures(sigma, graph, stage, {
        view: (): GestureView => ({
          ...callbacks.current,
          selectionMode: callbacks.current.mode,
          box: boxRef.current,
          lasso: lassoRef.current,
          line: lineRef.current,
        }),
        select: (id) => {
          setOwn({ graph, id, many: NONE, boxed: false });
          callbacks.current.onSelect?.(id);
        },
        selectMany: (ids, by) => {
          setOwn({ graph, id: null, many: ids, boxed: by });
          callbacks.current.onSelectMany?.(ids, by, between(ids));
        },
        toggleMany: (id) => toggleRef.current(id),
        connect: (target) => {
          const source = callbacks.current.connecting;
          if (source === null) return;
          setEnded(source);
          callbacks.current.onConnect?.(source, target);
        },
        cancelConnect: () => {
          setEnded(callbacks.current.connecting);
          callbacks.current.onConnectCancel?.();
        },
        // A layout kosmeo drags lets the graph follow the node; any other still running would take the node back. The
        // bounding box holds from here: Sigma reads the pointer in graph units through it, and the nodes that follow
        // would change the graph's extent, and with it the scale, under the pointer
        dragStart: () => {
          if (!sigma.getCustomBBox()) sigma.setCustomBBox(sigma.getBBox());
          if (!run?.canDrag?.()) run?.stop();
        },
        dragMove: (id) => {
          const { x, y } = graph.getNodeAttributes(id);
          run?.drag?.(id, x, y);
        },
        dropped: (id) => {
          const was = isPinned(id);
          const { x, y } = graph.getNodeAttributes(id);
          pins.set(id, { x, y });
          run?.release?.(id);
          if (!was) callbacks.current.onPin?.(id);
        },
      });
      if (typeof ResizeObserver === "function") {
        let hidden = false;
        resize = new ResizeObserver(() => {
          // A hidden stage (a page over the workbench) has no size: keep the last one, so nothing is projected onto
          // 0 by 0, and redraw at the real size when it shows again
          if (stage.clientWidth === 0 || stage.clientHeight === 0) {
            hidden = true;
            return;
          }
          if (pendingRun) {
            const go = pendingRun;
            pendingRun = null;
            setFlat(false);
            go();
          }
          // The observer's first report is the size Sigma started at: no full refresh then (on 25,000 edges, 80 ms)
          const { width, height } = sigma.getDimensions();
          if (hidden || stage.clientWidth !== width || stage.clientHeight !== height) {
            hidden = false;
            sigma.resize();
            sigma.refresh();
          }
          shownAgain.current();
        });
        resize.observe(stage);
      }
      if (worker) {
        created.placeLabels(false);
        // kosmeo was done first: the swap took its final positions in, drawn on the renderer's first frame
        if (doneFirst) finish(created, false);
        // kosmeo runs since before the renderer: its progress shows from now
        else if (run) run.reveal?.();
        else {
          // A page shown over the workbench does not pause it: the run is bounded by its time limit (30 s by default), and the
          // fit waits until the stage has a size again
          setLayout("running");
          // Held behind the layout note, nobody sees the steps: the renderer draws only the result
          const go = () => (run = begin(stopped, capMs.current, { detached: plan.hold }));
          // kosmeo lays the graph out for the box it is drawn in: on a stage without a size yet (its styles still on
          // the way), the run starts with the stage's first size, which the observer reports
          if (engine && resize && (stage.clientWidth === 0 || stage.clientHeight === 0)) {
            pendingRun = go;
            // A collapsed tab or a hidden page waits in silence; a stage that is shown, as wide as its container and 0
            // high is an app's container without a height
            if (stage.checkVisibility?.() && stage.clientWidth > 0 && stage.clientHeight === 0) {
              setFlat(true);
              if (!warnedFlat.current) {
                warnedFlat.current = true;
                console.warn("kosmeo-view: the graph view has no height, so its layout waits: give its container a height");
              }
            }
          } else go();
        }
      } else {
        created.placeLabels(true);
        setLayout("done");
      }
      const api: InternalGraphViewApi = {
        graph,
        sigma,
        focusTarget: () => focusRef.current!,
        unpin: (id) => {
          // Pins given through pinnedIds are the app's, and a view that went holds none
          if (gone || callbacks.current.pinnedIds !== undefined || !pins.delete(id)) return;
          // A layout under way places its held nodes again when it stops: this one is no longer among them
          held.delete(id);
          if (graph.hasNode(id)) graph.removeNodeAttribute(id, "fixed");
          // kosmeo frees it, and relaxes the graph around it once done
          run?.release?.(id, true);
        },
        screenOf: (id) => {
          // Framed positions, also in the task that swapped this graph in, before Sigma's frame
          if (!gone) created.drawSwapped();
          const data = !gone && graph.hasNode(id) ? sigma.getNodeDisplayData(id) : undefined;
          const box = stage.getBoundingClientRect();
          if (!data || box.width === 0 || box.height === 0) return null;
          const at = sigma.framedGraphToViewport({ x: data.x, y: data.y });
          return { x: box.left + at.x, y: box.top + at.y };
        },
        layoutState: () => (layoutNow === "done" ? "done" : plan.hold ? "held" : "running"),
        drawing: () => ({ ...created.drawing(), edgeTint: tintsEdges(graph, liveRef.current.density ?? {}), stopped: run?.stopped?.() ?? null, run: ran }),
        fit: () => {
          if (!gone) fitNow.current();
        },
        showLayers: (data) => {
          if (!gone) setLayersOf(data ? { graph, data } : null);
        },
        settled: () =>
          new Promise<void>((resolve, reject) => {
            if (gone) return reject(viewGone());
            waiting.add(reject);
            // Each frame: the layout is done, the fit has run (not waiting for a size), no ease or other camera
            // animation runs, the density pass has run, and the camera did not move since the frame before
            let last: CameraState | null = null;
            const check = () => {
              if (gone) return;
              const camera = sigma.getCamera();
              const still =
                layoutNow === "done" &&
                fitOf.current === plan &&
                !pendingFit.current &&
                eased.current === null &&
                !camera.isAnimating() &&
                !created.inkPending();
              const now = camera.getState();
              if (still && last !== null && sameCamera(now, last)) {
                waiting.delete(reject);
                return resolve();
              }
              last = still ? now : null;
              requestAnimationFrame(check);
            };
            check();
          }),
      };
      callbacks.current.onReady?.(api);
    };

    void own.ready.then(async (created) => {
      if (cancelled) return;
      if (!created) return noRenderer();
      // Taking in the graph is a task of its own (on 25,000 edges, 50 to 100 ms): after a click, React runs this
      // effect in the click's task
      await nextTask();
      if (cancelled) return;
      // An early kosmeo run still under way: the renderer waits for it when kosmeo is predicted to be done before a full
      // refresh would be (the one after a run the renderer was first for), so it takes the final positions in
      if (early && !doneFirst && run?.isRunning()) {
        const budget = swapBudget(engineStart.waitMs, engineRate.get(rateKey), performance.now() - earlyAt, graph.size);
        if ("swapped" in budget) lastSwap = budget;
        else {
          const t0 = performance.now();
          await new Promise<void>((resolve) => {
            heardDone = resolve;
            setTimeout(resolve, budget.wait);
          });
          lastSwap = { waited: Math.round(performance.now() - t0), first: doneFirst };
          if (cancelled) return;
        }
      } else if (early) lastSwap = { swapped: "kosmeo was done first" };
      created.swap(graph);
      started(created);
    });

    return () => {
      cancelled = true;
      gone = true;
      setFlat(false);
      for (const reject of waiting) reject(viewGone());
      waiting.clear();
      run?.stop();
      if (placed) graph.forEachNode((id, { x, y }) => void (isPinned(id) && pins.set(id, { x, y })));
      resize?.disconnect();
      unwire?.();
      // An edit replaced before the renderer took it hands on the view its own positions came from, so the next edit
      // still takes it over
      if (!renderer && still && view.current?.graph === from) view.current = { ...view.current, graph };
      if (renderer) {
        // The view this graph leaves, also one never drawn: where an ease the view started (a fit, a pan) was going,
        // else the camera now, so the next update does not take over a frame from mid-way
        const { sigma } = renderer;
        view.current = { graph, bbox: sigma.getCustomBBox() ?? sigma.getBBox(), camera: eased.current ?? sigma.getCamera().getState() };
        if (onFrame) sigma.removeListener("afterRender", onFrame);
        callbacks.current.onReady?.(null);
      }
      rendererRef.current = null;
      rendererGraph.current = null;
      stage.style.visibility = "";
    };
  }, [
    graph,
    plan,
    pins,
    places,
    kept,
    from,
    still,
    anchor,
    warmEdit,
    hideMove,
    arrangement,
    engine,
    expanding,
    view,
    hostRef,
    liveRef,
    result,
    givenBox,
    layoutName,
  ]);

  // The fitted camera: the whole graph, clear of the floating legend
  const coverRef = useRef(shellCover);
  // The hidden nodes, read at the next fit: hiding a category or a style change must not refit the camera
  const hiddenRef = useRef(hidden);
  useLayoutEffect(() => {
    hiddenRef.current = hidden;
  }, [hidden]);
  useLayoutEffect(() => {
    coverRef.current = shellCover;
  }, [shellCover]);
  const obstacles = useCallback((): [number, number, number, number][] => {
    const boxes = floats().map((b): [number, number, number, number] => [b.left, b.top, b.right, b.bottom]);
    const stage = stageRef.current;
    // The band a drawer covers: no caption goes under it
    const covered = coverRef.current;
    if (stage && covered > 0) boxes.push([0, stage.clientHeight - covered, stage.clientWidth, stage.clientHeight]);
    // The path's badges: no caption goes under one
    const box = stage?.getBoundingClientRect();
    for (const badge of badgesRef.current?.querySelectorAll<HTMLElement>(".gu-graph-badge:not([hidden])") ?? []) {
      const at = badge.getBoundingClientRect();
      if (box) boxes.push([at.left - box.left, at.top - box.top, at.right - box.left, at.bottom - box.top]);
    }
    return boxes;
  }, [floats]);
  // Labels keep clear of the legend and the tools: their boxes go to the label placement, which places again
  const syncObstacles = useCallback(() => {
    const boxes = obstacles();
    liveRef.current.obstacles = boxes.length > 0 ? boxes : undefined;
    rendererRef.current?.relabel();
  }, [obstacles, liveRef]);
  // The circle layouts draw the graph on a ring: captions point away from its centre
  const radial = layoutName === "circular" || layoutName === "circle";
  useLayoutEffect(() => {
    if (liveRef.current.radial === radial) return;
    liveRef.current.radial = radial;
    rendererRef.current?.relabel();
  }, [radial, liveRef]);
  useLayoutEffect(() => {
    if (liveRef.current.captions === showLabels) return;
    liveRef.current.captions = showLabels;
    rendererRef.current?.relabel();
  }, [showLabels, liveRef]);
  // A change after the renderer started (its start reads naturalRef)
  useEffect(() => {
    rendererRef.current?.natural(fitNatural && layoutName !== "given");
  }, [fitNatural, layoutName]);
  const fitted = useCallback(() => {
    const sigma = rendererRef.current?.sigma;
    const stage = stageRef.current;
    if (!sigma || !stage) return null;
    // A graph swapped in and not drawn yet has graph coordinates for display data and Sigma's last framing, and a fit
    // read from them (a one-node result has no layout to wait for, a given one none either) aims where the graph is not
    rendererRef.current!.drawSwapped();
    const rect = stage.getBoundingClientRect();
    // Given positions in a box: the whole box, as Sigma frames it, moved and shrunk clear of the floats if they cover it
    if (layoutName === "given" && givenBox) {
      const bounds = viewBoxBounds(givenBox);
      const corner = (x: number, y: number) => sigma.graphToViewport({ x, y }, { cameraState: DEFAULT_CAMERA });
      const a = corner(bounds.x[0], bounds.y[1]);
      const b = corner(bounds.x[1], bounds.y[0]);
      const box = { left: Math.min(a.x, b.x), top: Math.min(a.y, b.y), right: Math.max(a.x, b.x), bottom: Math.max(a.y, b.y) };
      const view = { width: rect.width, height: rect.height, cover: coverRef.current };
      const captions: BoxCaption[] = [];
      graph.forEachNode((id, { x, y, size, label }) => {
        if (typeof label !== "string" || label === "" || hiddenRef.current.has(id)) return;
        // The graph's y grows up, the box's down
        captions.push({ x: x - givenBox.x, y: -y - givenBox.y, r: size, width: rendererRef.current!.captionWidth(label) });
      });
      return fitBox(
        { ...view, viewportToFramed: (point, cameraState) => sigma.viewportToFramedGraph(point, { cameraState }) },
        box,
        floats(),
        captions,
        (box.right - box.left) / givenBox.width,
      );
    }
    const renderer = rendererRef.current!;
    const nodes: FitView["nodes"] = [];
    // The renderer places captions up to PLACED_LABELS_MAX nodes; above, Sigma's grid shows a few, and the fit keeps
    // no room for them. Hidden nodes draw no caption
    const captions = graph.order <= PLACED_LABELS_MAX;
    graph.forEachNode((node, attrs) => {
      const data = sigma.getNodeDisplayData(node);
      // The lower layer (2.5D) is not framed, except what the selection raises
      if (!data || (attrs.background === true && !(sigma.getNodeState(node) as { isRaised?: boolean }).isRaised)) return;
      const label = captions && typeof attrs.label === "string" && attrs.label !== "" && !hiddenRef.current.has(node) ? attrs.label : null;
      nodes.push({
        x: data.x,
        y: data.y,
        // Never the density's shrunk size (inkSize): its pass runs on a timer, before or after this fit, and the fit
        // must frame the graph the same either way
        size: Math.max(data.size, (attrs.size as number | undefined) ?? 5),
        ...(label === null
          ? {}
          : {
              caption: renderer.captionWidth(label),
              id: node,
              degree: graph.degree(node),
              ...(radial ? { side: (sigma.getNodeState(node) as { labelSide?: string }).labelSide } : {}),
            }),
      });
    });
    return fitCamera(
      {
        width: rect.width,
        height: rect.height,
        // A drawer over the stage's bottom (the simple shell's results, even folded) hides what is under it
        cover: coverRef.current,
        nodes,
        radial,
        framedToViewport: (point, cameraState) => sigma.framedGraphToViewport(point, { cameraState }),
        viewportToFramed: (point, cameraState) => sigma.viewportToFramedGraph(point, { cameraState }),
      },
      floats(),
    );
  }, [graph, floats, layoutName, givenBox, radial]);
  /** The camera that frames these nodes (a search's matches), clear of the floats; null without a renderer or a size. */
  const framed = useCallback(
    (ids: readonly string[]) => {
      const sigma = rendererRef.current?.sigma;
      const stage = stageRef.current;
      if (!sigma || !stage) return null;
      rendererRef.current!.drawSwapped();
      const rect = stage.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return null;
      const nodes = ids.flatMap((id) => {
        const data = graph.hasNode(id) ? sigma.getNodeDisplayData(id) : undefined;
        return data ? [{ x: data.x, y: data.y, size: data.size }] : [];
      });
      return frameCamera(
        {
          width: rect.width,
          height: rect.height,
          cover: coverRef.current,
          nodes,
          framedToViewport: (point, cameraState) => sigma.framedGraphToViewport(point, { cameraState }),
          viewportToFramed: (point, cameraState) => sigma.viewportToFramedGraph(point, { cameraState }),
        },
        floats(),
      );
    },
    [graph, floats],
  );

  // Where the last fit put the camera, for this graph: a drawer that opens, folds or resizes fits again while the
  // camera is still there (the user has not moved it), as a fit made under a drawer that then folded (a run whose
  // result has a graph) would otherwise leave the graph where only the drawer's old edge showed it
  const fitAim = useRef<{ graph: MultiDirectedGraph; state: CameraState; easing: boolean } | null>(null);
  const aimFit = useCallback(
    (state: CameraState, ease: boolean, duration?: number) => {
      const cam = rendererRef.current?.sigma.getCamera();
      if (!cam) return;
      const aim = { graph, state, easing: ease };
      fitAim.current = aim;
      if (!ease) {
        cam.setState(state);
        // Sigma may clamp the state it is given: what it shows is what a later change compares with
        aim.state = cam.getState();
        return;
      }
      // Any later camera animation (a zoom, a pan, another fit) settles this one, after which only the camera's state
      // counts: a user's zoom under way is never taken for the fit's own ease
      void easeTo(easing, cam, state, duration).then(() => {
        aim.easing = false;
        aim.state = cam.getState();
      });
    },
    [graph],
  );
  const coverFitted = useRef(shellCover);
  useEffect(() => {
    const stage = stageRef.current;
    // A page over the view hides the stage and drops the cover to 0: neither is the drawer's, and nothing is recorded,
    // so the view comes back as it was
    if (!stage || stage.clientWidth === 0 || stage.clientHeight === 0) return;
    const before = coverFitted.current;
    coverFitted.current = shellCover;
    // A node or relationship of this graph that is selected pans clear of the drawer instead (below); one kept from
    // an earlier result does not
    const selectedHere = selected !== null && (graph.hasNode(selected) || graph.hasEdge(selected));
    if (before === shellCover || layout !== "done" || selectedHere) return;
    const aim = fitAim.current;
    const cam = rendererRef.current?.sigma.getCamera();
    if (!aim || aim.graph !== graph || !cam) return;
    // Not the fit's own ease: any animation under way is the user's (a zoom button's moves the camera only from its
    // next frame), and a camera off the fit's place was moved
    if (!aim.easing && (cam.isAnimating() || !sameCamera(cam.getState(), aim.state))) return;
    const state = fitted();
    if (state) aimFit(state, !prefersReducedMotion());
  }, [shellCover, layout, selected, graph, fitted, aimFit]);

  // Once the layout is done, the camera fits the graph clear of the legend (a worker layout in view eases there). A
  // stage without a size (hidden behind a page) cannot be fitted: the fit waits until it shows
  useEffect(() => {
    if (layout !== "done") return;
    const sigma = rendererRef.current?.sigma;
    const stage = stageRef.current;
    if (!sigma || !stage) return;
    if (restored.current === plan) {
      fitOf.current = plan;
      syncObstacles();
      // A viewBox framed at the start keeps clear of the floats too; a camera the user or an expansion moved stays
      if (layoutName !== "given" || !givenBox || !sameCamera(sigma.getCamera().getState(), DEFAULT_CAMERA)) return;
      if (stage.clientWidth === 0 || stage.clientHeight === 0) {
        pendingFit.current = true;
        return;
      }
      const state = fitted();
      if (!state) return;
      // Sigma's own frame is not moved to, only recorded: a drawer that opens or folds later fits from it
      if (sameCamera(state, DEFAULT_CAMERA)) fitAim.current = { graph, state, easing: false };
      else aimFit(state, false);
      return;
    }
    if (stage.clientWidth === 0 || stage.clientHeight === 0) {
      pendingFit.current = true;
      return;
    }
    syncObstacles();
    // No refresh first: on 5,000 nodes it is a 140 ms task, and the drawn positions are at most a frame old here
    const state = fitted();
    fitOf.current = plan;
    if (!state) return;
    const ease = plan.iterations === null && !plan.hold && !prefersReducedMotion();
    aimFit(state, ease);
  }, [layout, fitted, plan, syncObstacles, aimFit, layoutName, givenBox, graph]);

  useLayoutEffect(() => {
    shownAgain.current = () => {
      syncObstacles();
      if (!pendingFit.current) return;
      pendingFit.current = false;
      const state = fitted();
      fitOf.current = plan;
      if (state) aimFit(state, false);
    };
  });

  // A legend that changes (new labels, other counts) changes its box; so does one whose font loads late or whose rows
  // restyle, and the tools as the app changes them, which the observer catches. It places labels again only when a
  // box moved
  const hasTools = isSlotContent(tools) || onShowLabelsChange !== undefined;
  const ranNow = ranOf?.plan === plan ? ranOf : null;
  const hasMeter = meter && engine !== null && plan.iterations === null && ranNow?.run !== null;
  useEffect(() => {
    if (layout !== "done") return;
    syncObstacles();
    const floats = [...(rootRef.current?.querySelectorAll(".gu-legend, .gu-graph-tools, .gu-graph-meter") ?? [])];
    if (floats.length === 0 || typeof ResizeObserver !== "function") return;
    const watch = new ResizeObserver(() => {
      if (JSON.stringify(obstacles()) !== JSON.stringify(liveRef.current.obstacles ?? [])) syncObstacles();
    });
    for (const float of floats) watch.observe(float);
    return () => watch.disconnect();
    // shellCover: a drawer that opens or folds moves the band captions keep clear of
  }, [entries, layout, syncObstacles, obstacles, liveRef, hasTools, hasMeter, shellCover]);

  // The floats along the bottom (the legend, Box select) keep clear of the app's tools and note along the top: the
  // bottom of the lowest, plus a gap, goes on the view as --gu-graph-top-clear, which their heights and room read
  const fallbackNote = fellBack ? texts.layoutFallback(fellBack.preset, fellBack.error, fellBack.ran) : null;
  const elsewhereNote = places?.elsewhere ? texts.elsewhere(places.elsewhere) : null;
  const hasNote = isSlotContent(note) || fallbackNote !== null || elsewhereNote !== null || aroundNote !== null;
  useEffect(() => {
    const root = rootRef.current;
    const top = root?.querySelector<HTMLElement>(".gu-graph-top");
    if (!root || !top) return;
    const measure = () => {
      const base = root.getBoundingClientRect().top;
      const bottoms = [...top.querySelectorAll<HTMLElement>(".gu-graph-tools, .gu-graph-note > .gu-float")]
        .map((el) => el.getBoundingClientRect())
        .filter((b) => b.height > 0)
        .map((b) => b.bottom - base);
      if (bottoms.length > 0) root.style.setProperty("--gu-graph-top-clear", `${Math.ceil(Math.max(...bottoms)) + 8}px`);
      else root.style.removeProperty("--gu-graph-top-clear");
    };
    measure();
    if (typeof ResizeObserver !== "function") return;
    // The top grows as the tools wrap or the note shows; the view's own size moves the tools under the switch at 600px
    const watch = new ResizeObserver(measure);
    watch.observe(top);
    watch.observe(root);
    return () => watch.disconnect();
  }, [hasTools, hasNote]);

  // On a phone the inspector drawer covers the bottom of the graph: when it opens, the selected node pans (no zoom) to
  // the middle of what stays in view; a later selection, or one made under a cover that was there first (a folded
  // header), pans only when its node is out of that view. A drawer that
  // grows or shrinks keeps the node it centred in the middle, unless the camera moved since
  const cover = shellCover;
  const coveredBefore = useRef(0);
  const centred = useRef<{ id: string; state: CameraState; easing: boolean } | null>(null);
  useEffect(() => {
    const sigma = rendererRef.current?.sigma;
    const stage = stageRef.current;
    if (cover <= 0) {
      // A page over the workbench hides the drawer with the graph: the drawer was not closed, so coming back is no
      // opening
      const hidden = stage !== null && (stage.clientWidth === 0 || stage.clientHeight === 0);
      // The next drawer is an opening, whose pan replaces the record in `centred`
      if (!hidden) coveredBefore.current = 0;
      return;
    }
    // The drawer counts as opened until the graph is there to move, so a drawer measured before the layout is done
    // still centres the node once it is
    if (!sigma || !stage || layout !== "done") return;
    // A selected relationship pans by its middle, as a node by its centre
    const ends = selected === null ? [] : graph.hasNode(selected) ? [selected] : graph.hasEdge(selected) ? graph.extremities(selected) : [];
    if (selected === null || ends.length === 0) {
      // Nothing of this graph selected: a cover there already (the simple shell's folded results header) is no opening
      // for the next selection, which then pans only when it is out of what shows
      coveredBefore.current = cover;
      return;
    }
    // An update without a layout (an edit) is restored with no fit, so nothing has drawn it yet: frame it first
    rendererRef.current?.drawSwapped();
    const shown = ends.map((id) => sigma.getNodeDisplayData(id));
    if (shown.length === 0 || shown.some((d) => !d)) return;
    const data = { x: shown.reduce((sum, d) => sum + d!.x, 0) / shown.length, y: shown.reduce((sum, d) => sum + d!.y, 0) / shown.length };
    const opened = coveredBefore.current === 0;
    const resized = !opened && cover !== coveredBefore.current;
    coveredBefore.current = cover;
    const width = stage.clientWidth;
    const visible = stage.clientHeight - cover;
    if (visible <= 0) return;
    const cam = sigma.getCamera();
    const last = centred.current;
    const kept = resized && last !== null && last.id === selected && (last.easing || sameCamera(cam.getState(), last.state));
    const at = sigma.framedGraphToViewport({ x: data.x, y: data.y });
    if (!opened && !kept && at.x >= 0 && at.x <= width && at.y >= 0 && at.y <= visible) return;
    const state = panTo(
      { viewportToFramed: (point, cameraState) => sigma.viewportToFramedGraph(point, { cameraState }) },
      cam.getState(),
      { x: data.x, y: data.y },
      { x: width / 2, y: visible / 2 },
    );
    // The camera's own state after the move is what a later height change compares with, as Sigma may clamp the aim
    const aim = { id: selected, state, easing: false };
    centred.current = aim;
    if (prefersReducedMotion()) {
      cam.setState(state);
      aim.state = cam.getState();
    } else {
      // Any later camera animation (a zoom, a fit) settles this one, after which only the camera's state counts
      aim.easing = true;
      void easeTo(easing, cam, state).then(() => {
        aim.easing = false;
        aim.state = cam.getState();
      });
    }
  }, [cover, selected, graph, layout]);

  // A search moves the camera: to frame its matches once per set of them (the same matches under another text, or
  // after the user panned, leave it), then to centre the match `highlightIndex` picks each time that changes
  const sought = useRef<{ key: string | null; centred: string | null }>({ key: null, centred: null });
  useEffect(() => {
    if (layout !== "done") return;
    const was = sought.current;
    if (matches.length === 0) {
      sought.current = { key: null, centred: null };
      return;
    }
    const sigma = rendererRef.current?.sigma;
    const stage = stageRef.current;
    if (!sigma || !stage) return;
    let state: CameraState | null = null;
    if (was.key !== matchesKey) {
      state = framed(matches);
      // A stage without a size frames nothing: it frames once it has the matches again
      if (state) sought.current = { key: matchesKey, centred: centredMatch };
    } else if (centredMatch !== null && centredMatch !== was.centred && graph.hasNode(centredMatch)) {
      const box = stage.getBoundingClientRect();
      const data = sigma.getNodeDisplayData(centredMatch);
      if (!data || box.width === 0 || box.height === 0) return;
      state = panTo(
        { viewportToFramed: (point, cameraState) => sigma.viewportToFramedGraph(point, { cameraState }) },
        sigma.getCamera().getState(),
        { x: data.x, y: data.y },
        { x: box.width / 2, y: Math.max(0, box.height - coverRef.current) / 2 },
      );
      sought.current = { key: matchesKey, centred: centredMatch };
    }
    if (!state) return;
    const cam = sigma.getCamera();
    if (prefersReducedMotion()) cam.setState(state);
    else void easeTo(easing, cam, state);
    // matchesKey stands for the matches' content
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [matchesKey, centredMatch, layout, framed, graph]);

  const camera = useCallback(
    (move: "in" | "out" | "fit") => {
      const cam = rendererRef.current?.sigma.getCamera();
      if (!cam) return;
      const duration = prefersReducedMotion() ? 0 : ZOOM_DURATION;
      // As Sigma's zoomIn and zoomOut (by its factor of 1.5), through easeTo so a graph that goes mid-zoom leaves its end
      const ratio = cam.getState().ratio;
      if (move === "in") void easeTo(easing, cam, { ...cam.getState(), ratio: ratio / ZOOM_FACTOR }, duration);
      else if (move === "out") void easeTo(easing, cam, { ...cam.getState(), ratio: ratio * ZOOM_FACTOR }, duration);
      else {
        const state = fitted();
        if (state) aimFit(state, duration > 0, duration);
      }
    },
    [fitted, aimFit],
  );
  useLayoutEffect(() => {
    fitNow.current = () => camera("fit");
  });

  // A press on the stage while a text field or editor has focus, and only then, takes focus to the canvas, so an app's
  // keys stop typing there; held for the press's mousedown, which would otherwise move focus on to the page
  const pressFocus = useRef(false);
  const onStagePress = () => {
    pressFocus.current = isEditableTarget(document.activeElement) && focusRef.current !== null;
    if (!pressFocus.current) return;
    focusRef.current!.focus({ preventScroll: true });
    setFocused("press");
  };

  const keysId = useId();
  const onKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    const sigma = rendererRef.current?.sigma;
    const stage = stageRef.current;
    // Alt, Control and Meta keys belong to the browser and the app (Alt+ArrowLeft, Ctrl+Home)
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || !sigma || !stage || reachable.length === 0) return;
    const at = (id: string) => sigma.graphToViewport({ x: graph.getNodeAttribute(id, "x"), y: graph.getNodeAttribute(id, "y") });
    const moveTo = (id: string | null) => {
      e.preventDefault();
      if (id === null) return;
      setCursorOf({ graph, id });
      setEdgeCursorOf(null);
      setNoneOf(null);
    };
    const direction = ARROWS[e.key];
    if (direction) {
      // The first arrow starts on the selected node, else on the first one
      if (cursor === null) return moveTo(selected !== null && reachable.includes(selected) ? selected : reachable[0]);
      return moveTo(nearestInDirection(cursor, new Map(reachable.map((id) => [id, at(id)])), direction));
    }
    if (e.key === "Home") return moveTo(reachable[0]);
    if (e.key === "End") return moveTo(reachable[reachable.length - 1]);
    if (e.key === "r" || e.key === "R") {
      e.preventDefault();
      // Before the cursor starts, R starts it where an arrow would: the selected node, else the first one
      const node = cursor ?? (selected !== null && reachable.includes(selected) ? selected : reachable[0]);
      const list = node === cursor ? relationships : relationshipsOf(node);
      if (node !== cursor) setCursorOf({ graph, id: node });
      if (list.length === 0) {
        setEdgeCursorOf(null);
        setNoneOf({ graph, node });
        return;
      }
      const n = list.length;
      const now = edgeCursor === null || node !== cursor ? -1 : list.indexOf(edgeCursor);
      const next = e.shiftKey ? (now <= 0 ? n - 1 : now - 1) : (now + 1) % n;
      setEdgeCursorOf({ graph, node, id: list[next] });
      return;
    }
    // P and Shift+P walk the path between the selected nodes, node by node
    if ((e.key === "p" || e.key === "P") && walk.length > 0) {
      const now = cursor === null ? -1 : walk.indexOf(cursor);
      return moveTo(walk[e.shiftKey ? (now <= 0 ? walk.length - 1 : now - 1) : (now + 1) % walk.length]);
    }
    if (cursor === null) return;
    if (edgeCursor !== null) {
      // On a relationship: Enter selects it (a connect takes only nodes), the menu opens at its middle, Escape goes
      // back to the node
      if (e.key === "Enter") {
        e.preventDefault();
        if (connecting !== null) return;
        setOwn({ graph, id: edgeCursor, many: NONE, boxed: false });
        onSelect?.(edgeCursor);
      } else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
        e.preventDefault();
        const a = at(graph.source(edgeCursor));
        const b = at(graph.target(edgeCursor));
        const box = stage.getBoundingClientRect();
        onContextMenu?.({ kind: "edge", id: edgeCursor }, { x: box.left + (a.x + b.x) / 2, y: box.top + (a.y + b.y) / 2 });
      } else if (e.key === "Escape") {
        e.preventDefault();
        setEdgeCursorOf(null);
      }
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      // As a click on the node: it finishes a connect under way, else selects; with Shift, as a Shift+click
      if (connecting === null && e.shiftKey && onSelectMany) toggleRef.current(cursor);
      else if (connecting === null) {
        setOwn({ graph, id: cursor, many: NONE, boxed: false });
        onSelect?.(cursor);
      } else if (cursor !== connecting) {
        setEnded(connecting);
        onConnect?.(connecting, cursor);
      }
    } else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
      e.preventDefault();
      const p = at(cursor);
      const box = stage.getBoundingClientRect();
      onContextMenu?.({ kind: "node", id: cursor }, { x: box.left + p.x, y: box.top + p.y });
    } else if (e.key === "Escape") {
      e.preventDefault();
      setCursorOf(null);
    }
  };

  const layoutNote = plan.hold && layout !== "done" && graph.order > LAYOUT_NOTE_ABOVE;
  // The floats show only beside a drawn graph; a failure or the layout note stands in for them
  const showFloats = !failed && !flat && !layoutNote;
  return (
    // The floating controls sit above what covers the stage's bottom (a drawer), so none is hidden under it
    <div
      className="gu-graph"
      data-layout={layout}
      data-stage={stage === "surface" ? "surface" : undefined}
      data-flat={flat || undefined}
      ref={rootRef}
      style={{ "--gu-graph-cover": `${cover}px` } as CSSProperties}
    >
      {earth ? (
        <svg className="gu-graph-map" aria-hidden="true">
          <path ref={gridRef} />
        </svg>
      ) : null}
      <div
        className="gu-graph-stage"
        ref={stageRef}
        onPointerDownCapture={onStagePress}
        onMouseDownCapture={(e) => {
          if (pressFocus.current) e.preventDefault();
        }}
      />
      {showFloats && badges.length > 0 ? (
        <div className="gu-graph-badges" ref={badgesRef} aria-hidden="true">
          {badges.map((badge) => (
            <span key={badge.id} className="gu-graph-badge" data-node={badge.id} hidden>
              {badge.text}
            </span>
          ))}
        </div>
      ) : null}
      {/* The app's tools first in the Tab order, before the canvas, at the top as they are on screen */}
      {showFloats ? (
        <div className="gu-graph-top">
          {hasTools ? (
            <div className="gu-float gu-graph-tools">
              {onShowLabelsChange ? (
                <Toggle className="gu-choice-item gu-graph-switch" pressed={showLabels} onPressedChange={onShowLabelsChange}>
                  Labels
                </Toggle>
              ) : null}
              {tools}
            </div>
          ) : null}
          {/* Mounted from the start: a live region born with its text can go unannounced */}
          <div className="gu-graph-note" role="status">
            {isSlotContent(note) ? <p className="gu-float">{note}</p> : null}
            {fallbackNote ? <p className="gu-float">{fallbackNote}</p> : null}
            {aroundNote ? <p className="gu-float">{aroundNote}</p> : null}
            {elsewhereNote ? <p className="gu-float">{elsewhereNote}</p> : null}
            {centredMatch !== null ? <p className="gu-sr-only">{texts.highlightMatch(nameOf(centredMatch), matchAt! + 1, matches.length)}</p> : null}
            {pathNote}
          </div>
          {askButton}
        </div>
      ) : null}
      {/* Beside the stage, not around it: a click on the graph moves focus here only out of a text field (onStagePress) */}
      <div
        className="gu-graph-focus"
        ref={focusRef}
        role="group"
        aria-label="Graph canvas"
        aria-roledescription="graph"
        aria-describedby={keysId}
        tabIndex={0}
        // A pointer's focus shows no ring (graph.css) until a key the canvas takes
        data-pointer={focused === "press" || undefined}
        onKeyDown={(e) => {
          const taken = e.defaultPrevented;
          onKeyDown(e);
          if (!taken && e.defaultPrevented) setFocused("key");
        }}
        onFocus={() => setFocused("key")}
        onBlur={() => setFocused(false)}
        // Pointers pass through this element, so a context menu here comes from the keyboard, which keydown handled
        onContextMenu={(e) => e.preventDefault()}
      />
      {/* Read as the canvas's description only, out of the reading order */}
      <ul hidden id={keysId}>
        <li>Arrow keys move between nodes.</li>
        <li>Home and End go to the first and last node.</li>
        <li>R and Shift+R step through the node's relationships.</li>
        <li>Enter selects the node or relationship.</li>
        {onSelectMany ? <li>Shift+Enter adds the node to the selection or takes it out.</li> : null}
        {onContextMenu ? <li>Shift+F10 opens its menu.</li> : null}
        <li>Escape goes back to the node, then clears the cursor.</li>
        {walk.length > 0 ? <li>P and Shift+P step along the path between the selected nodes.</li> : null}
        {layers?.hidden ? <li>{loweredDescription(hiddenTypesOf(layers))}</li> : null}
      </ul>
      <div className="gu-graph-box" ref={boxRef} />
      <svg className="gu-graph-lasso" aria-hidden="true">
        <polygon ref={lassoRef} />
      </svg>
      {connecting !== null ? (
        <svg className="gu-graph-connect" aria-hidden="true">
          <line ref={lineRef} />
        </svg>
      ) : null}
      {failed ? (
        <ViewNote kind="note" message={failed.load === undefined ? texts.noWebgl : `${texts.loadFailed} (${failed.load})`} />
      ) : flat ? (
        <ViewNote kind="note" message={texts.noSize} />
      ) : layoutNote ? (
        <ViewNote kind="note" message={texts.layout} />
      ) : (
        <>
          {/* Only beside a drawn graph: the notes above are the status there */}
          <div className="gu-sr-only" role="status" aria-label="Graph cursor">
            {announcement}
          </div>
          <Legend
            entries={entries}
            lowered={hiddenTypesOf(layers).flatMap((h) => (h.kind === "node" ? [h.type] : []))}
            onShowLowered={onHideChange ? (type) => onHideChange(choiceOf(typesOf(hide).filter((h) => h.kind !== "node" || h.type !== type))) : undefined}
            hidden={hiddenCategories}
            onToggleHidden={onToggleCategory}
            folded={legendFolded}
            onFoldChange={onLegendFoldChange}
            defaultFolded={defaultLegendFolded}
          />
          {hasMeter ? <Meter run={ranNow?.run ?? null} text={texts.meter} /> : null}
          <ZoomControls onZoomIn={() => camera("in")} onZoomOut={() => camera("out")} onFit={() => camera("fit")} />
          {onSelectMany ? (
            <>
              <Tooltip content="Box select" side="left" type="label">
                <Toggle
                  className="gu-float gu-box-toggle"
                  aria-label="Box select"
                  pressed={mode === "box"}
                  onPressedChange={(pressed) => pickMode(pressed ? "box" : "click")}
                >
                  <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" focusable="false">
                    <rect x="3" y="3" width="10" height="10" strokeDasharray="2 2" />
                  </svg>
                </Toggle>
              </Tooltip>
              <Tooltip content="Lasso select" side="left" type="label">
                <Toggle
                  className="gu-float gu-lasso-toggle"
                  aria-label="Lasso select"
                  pressed={mode === "lasso"}
                  onPressedChange={(pressed) => pickMode(pressed ? "lasso" : "click")}
                >
                  <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" focusable="false">
                    <ellipse cx="8" cy="6.5" rx="5.5" ry="4" strokeDasharray="2 2" />
                    <path d="M8 10.5v2l-1.5 1.5" />
                  </svg>
                </Toggle>
              </Tooltip>
            </>
          ) : null}
        </>
      )}
    </div>
  );
}

/**
 * A graph in Sigma (WebGL), laid out by kosmeo (or on a circle, or at random), with the floating legend and zoom
 * controls. Without a graph to draw it shows a note instead: the app's `placeholder`, or its own (empty, no nodes,
 * no WebGL, failed to load). It assigns the graph's categories itself. Without a ThemeProvider or CategoryProvider
 * above, it uses the defaults: the dark theme and a registry of its own.
 */
export function GraphView(props: GraphViewProps) {
  return (
    <ViewDefaults>
      <GraphViewBody {...props} />
    </ViewDefaults>
  );
}

function GraphViewBody(props: GraphViewProps) {
  const { nodes, edges, placeholder, anchorId = null, relayout = "auto", layout = "classic", positionOf } = props;
  const mapped = positionOf !== undefined;
  // One graph per nodes and edges given: a new array is a new graph, the same ones the same
  const result = useMemo<GraphData | null>(() => (nodes ? graphData(nodes, edges ?? []) : null), [nodes, edges]);
  const texts = useMemo(() => viewNotes(props.notes), [props.notes]);
  const categories = useOptionalCategories();
  const categoryOf = categories?.categoryOf;
  // Where pinned nodes were, kept while the view shows a written state between two results
  // Two sets: a place in a layout says nothing on a map
  const [pins] = useState(() => ({ layout: new Map<string, Point>(), map: new Map<string, Point>() }));
  // The view as last drawn, kept like the pins
  const view = useRef<View | null>(null);
  // The one renderer, and what it reads by reference (the palette comes from the canvas before the renderer starts)
  const host = useRef<Host | null>(null);
  const live = useRef<Live>({ palette: DARK });
  // The renderer and its WebGL context last as long as the view
  useEffect(
    () => () => {
      const own = host.current;
      host.current = null;
      if (!own) return;
      own.dead = true;
      own.layer.remove();
      void own.ready.then((renderer) => renderer?.sigma.kill());
    },
    [],
  );
  // The page's engine worker, held while this view lays out with kosmeo: from the view's mount, also before its first
  // result (an app waiting on its query), so kosmeo's build has loaded when the first layout starts
  const engineLayout = !BUILT_IN_LAYOUTS.has(layout);
  useEffect(() => (engineLayout ? holdEngine() : undefined), [engineLayout]);
  // Built once per result; the graph outlives a written state, so the next result can keep its positions
  // A preset that refuses hide (tree, radial and the others that place by structure) lays out in 2D, without layers
  const hide = hideFor(layout, props.hide ?? null);
  const hideKey = hide ? JSON.stringify(hide) : null;
  const [shown, setShown] = useState<Shown>({
    result: null,
    graph: null,
    mapped,
    places: null,
    kept: null,
    from: null,
    still: false,
    anchor: null,
    warmEdit: false,
    layout,
    hide: hideKey,
    hideMove: false,
  });
  let note: ReactNode = null;
  // In a fragment, so a placeholder of 0 counts as a note below
  if (isSlotContent(placeholder)) note = <>{placeholder}</>;
  else if (!result) note = <ViewNote kind="note" message={texts.empty} />;
  else if (result.nodes.length === 0) note = <ViewNote kind="note" message={texts.noGraph} />;
  if (note || !result) {
    // The same result coming back after the note is laid out afresh
    if (shown.result !== null) setShown({ ...shown, result: null });
    return (
      <div className="gu-graph" data-layout="idle" data-stage={props.stage === "surface" ? "surface" : undefined}>
        {note}
      </div>
    );
  }
  let current = shown;
  if (shown.result !== result || shown.mapped !== mapped) {
    const graph = buildGraph(result, categoryOf, categories?.caption);
    // An edit ("none", or "warm" for kosmeo) is placed the same way; only kosmeo lays a warm one out after
    const edit = relayout === "none" || relayout === "warm";
    const grown =
      shown.graph && shown.mapped === mapped && (anchorId !== null || edit) ? placeFrom(graph, shown.graph, result, { anchorId, still: edit }) : null;
    const places = positionOf ? placeLocated(graph, result, positionOf, grown?.size ? shown.places?.frame : undefined) : null;
    // Another frame than the graph it grew from: the places there mean nothing here
    const before = places?.frame === shown.places?.frame ? grown : null;
    const any = before !== null && before.size > 0;
    const kept = new Map([...(before ?? []), ...(places?.at ?? [])]);
    current = {
      result,
      graph,
      mapped,
      places,
      kept: kept.size > 0 ? kept : null,
      from: any ? shown.graph : null,
      still: (any && edit) || (kept.size > 0 && kept.size === graph.order),
      anchor: any ? anchorId : null,
      warmEdit: any && relayout === "warm",
      layout,
      hide: hideKey,
      hideMove: false,
    };
    setShown(current);
  } else if (!shown.places && shown.layout !== layout) {
    current = { ...shown, kept: null, from: null, still: false, anchor: null, warmEdit: false, layout, hide: hideKey, hideMove: false };
    setShown(current);
  } else if (!shown.places && shown.hide !== hideKey) {
    // A new hidden type on a graph kosmeo lays out: its warm start from where the nodes are, which keeps the visible ones
    // in place (moveKind "hide"). Hide off only takes the layers away: the nodes stay where they are
    const graph = shown.graph!;
    const warm = hideKey !== null && !BUILT_IN_LAYOUTS.has(layout);
    const kept = warm ? new Map(graph.mapNodes((id, { x, y }) => [id, { x, y }] as const)) : null;
    current = kept ? { ...shown, kept, from: graph, still: true, anchor: null, warmEdit: true, hide: hideKey, hideMove: true } : { ...shown, hide: hideKey };
    setShown(current);
  }
  // Located nodes: the others laid out around them with the app's layout where it holds them still, else classic and a note
  const around = current.places ? (locatedLayout(layout, "2d") as EnginePreset) : null;
  const aroundNote = around !== null && !current.still && around !== layout ? texts.locatedLayout(layout) : null;
  return (
    <GraphCanvas
      {...props}
      {...(current.places ? { layout: "given", viewBox: undefined, hide: null, around, aroundNote } : { hide })}
      result={result}
      texts={texts}
      pins={current.places ? pins.map : pins.layout}
      places={current.places}
      view={view}
      hostRef={host}
      liveRef={live}
      graph={current.graph!}
      kept={current.kept}
      from={current.from}
      still={current.still}
      anchor={current.anchor}
      warmEdit={current.warmEdit}
      hideMove={current.hideMove}
    />
  );
}
