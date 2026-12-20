// The Sigma setup. GraphView loads this module on demand: sigma touches WebGL globals as it loads, so a browser
// without WebGL (or jsdom) fails here, where GraphView can catch it, and not when the package is imported.
import { layerBorder } from "@sigma/node-border";
import type { MultiDirectedGraph } from "graphology";
import Sigma from "sigma";
import { extremityArrow, layerPlain, pathCurved, pathLine, pathLoop, sdfCircle, sdfDiamond, sdfSquare, sdfTriangle } from "sigma/rendering";
import type { Palette } from "../theme/types.js";
import { EDGE_PICKING_PADDING } from "./gestures.js";
import { neighbourhood } from "./interaction.js";
import { DERIVED_SIZE, inkAlphaOf, raisedOf } from "./layers.js";
import {
  litFirst,
  LABEL_BOX,
  LABEL_GAP,
  LABEL_MARGIN,
  LABEL_SIZE,
  NATURAL_SCALE,
  EDGE_AWARE_MAX,
  PLACED_LABELS_MAX,
  placeLabels,
  radialSides,
  STAGE_PADDING,
  textMeasure,
  type LabelItem,
  type LabelSide,
} from "./labels.js";
import { prefersReducedMotion, ZOOM_DURATION } from "./motion.js";
import { autoAlpha, autoScale, chosen, hideOnMove, inkOf, median, RADIUS_MIN_PX, spacingOf, type DensityLook, type Drawing } from "./density.js";
import { FADED } from "./model.js";
import { drawnSize, FRAMED_GAP, FRAMED_LIT_RING, FRAMED_RING, type NodeShape } from "./shapes.js";

/** What GraphView hands the renderer by reference and updates, so the renderer never has to be rebuilt. */
export interface Live {
  /**
   * Read once, at the start, for the default ring and fill; a theme change reaches the drawing through the node and
   * edge attributes paintGraph writes.
   */
  palette: Palette;
  /** Boxes over the stage that labels keep clear of (the floating legend), in stage pixels. */
  obstacles?: [number, number, number, number][];
  /** The graph is drawn on a ring (the circle layouts): each caption goes away from the ring's centre first. */
  radial?: boolean;
  /** How the drawing adapts to the graph's density; read at each measure (reink() after a change). */
  density?: DensityLook;
  /** False takes every caption off but the hovered, selected and cursor node's (relabel() after a change). Default true. */
  captions?: boolean;
}

/** What the view shows on top of the selected node. */
export interface Emphasis {
  /** More selected nodes (a box selection), ringed like the selected one. */
  many?: ReadonlySet<string>;
  /** Nodes that stay lit while the rest dims (a highlight), or null for no highlight. */
  lit?: ReadonlySet<string> | null;
  /** Nodes hidden with their edges, kept in the graph and its layout. */
  hidden?: ReadonlySet<string>;
  /** A query's match: these nodes and edges stay lit, everything else fades. Null or missing is no match. */
  match?: { nodes: ReadonlySet<string>; edges: ReadonlySet<string> } | null;
  /** What the view's `shown` leaves out, faded as a match fades what it leaves out. Null or missing fades nothing. */
  faded?: { nodes: ReadonlySet<string>; edges: ReadonlySet<string> } | null;
  /** Edges hidden with both ends shown (the view's `shown` hiding what it leaves out). */
  hiddenEdges?: ReadonlySet<string>;
}

export interface Renderer {
  sigma: Sigma;
  /**
   * Index a graph for Sigma and draw it on the next frame: the graph it was created with (Sigma's start only sets up
   * WebGL, so each is a task of its own; call this before anything else), or another one in the same Sigma and WebGL
   * context, with the last graph on screen until then. The selection, highlight, hover and keyboard cursor start
   * clear, and the camera and framing start as a new renderer's do.
   */
  swap(graph: MultiDirectedGraph): void;
  /** The WebGL context was lost and the browser has not restored it. */
  lost(): boolean;
  /**
   * Ring the selected nodes (`id` and `emphasis.many`), light their relationships and dim the rest; with nothing
   * selected, a hovered node does the same. An `id` the graph has as an edge, not a node, is a selected relationship:
   * lit and drawn 2px, its two ends kept, the rest dimmed. A highlight takes over lit and dim: it dims what it does not match, also
   * the selection's neighbours, while the selected nodes keep their ring. A match is never dimmed by the selection or
   * a hover, only by a highlight. Hidden nodes are not drawn.
   * Unknown ids are left out. All of it is node and edge state: nothing moves and nothing is laid out again.
   */
  select(id: string | null, emphasis?: Emphasis): void;
  /**
   * On: place every label so none crosses a node or another label, again after each camera move or resize. Above 1,000
   * nodes only a match's labels are placed, and sigma's own label grid has the rest. Off: the grid for all, for a
   * layout in motion.
   */
  placeLabels(on: boolean): void;
  /** Captions or sizes changed: place the labels again (when placement is on). */
  relabel(): void;
  /** A caption's text width in pixels, as the label placement measures it. */
  captionWidth(label: string): number;
  /**
   * Draw now when the graph last swapped in has not been drawn yet, so Sigma's display data are framed for it (until
   * then they hold graph coordinates). The frame `swap` scheduled is then not drawn again. Call it before reading
   * display data right after a swap, as a fit does.
   */
  drawSwapped(): void;
  /**
   * Draw as an SVG with this `viewBox` size does, or as before (null): no stage padding, node and edge sizes in box
   * units, every caption on the right at 4 units and 11 units high, all scaling with the box and the zoom. The custom
   * bounding box itself is the caller's (`setCustomBBox`). Call it after each `swap`.
   */
  frame(box: { width: number; height: number } | null): void;
  /**
   * Draw a small graph at no more than NATURAL_SCALE pixels per graph unit, centred, or stretched to the stage as Sigma
   * frames it (false). A larger graph is framed as before either way.
   */
  natural(on: boolean): void;
  /**
   * The keyboard cursor, or null: drawn as a hovered node is (its relationships lit, the rest dimmed, its label shown
   * on top), also next to a selection, which keeps its ring. While set, the pointer's hover lights nothing. With `edge`
   * (one of the node's relationships) the cursor is on that relationship: it alone is lit, 2px, with its two ends.
   */
  cursor(id: string | null, edge?: string | null): void;
  /** What the drawing chose for the graph's density (the edge tint is paintGraph's, reported as false here). */
  drawing(): Drawing;
  inkPending(): boolean;
  /** Measure the density again now, after a change to `live.density`. */
  reink(): void;
}

/** In a framed box: the caption's size, in box units. */
const FRAMED_CAPTION = 11;
/** The caption's size Sigma is given in a framed box: its zoom ratio scales this to the caption and the gap alike. */
const FRAMED_LABEL_SIZE = (FRAMED_CAPTION * LABEL_MARGIN) / FRAMED_GAP;
/** The backing around a framed caption, in screen pixels: enough to keep a relationship's line off its text. */
const LABEL_BACKING_PX = 1;
/** Captions in a framed box draw at no less than this many screen pixels, however small the box draws. */
const CAPTION_MIN_PX = 11;
/** The ring's width outside a framed box, and in it the home page's strokes in box units (site.css: 1.5, lit 2.2). */
const RING = 2;
/** A relationship's width outside a framed box in px, and in it the home page's strokes in box units (site.css: 1, lit 2). */
const EDGE = 1;
const LIT_EDGE = 2;
/**
 * The narrowest ring drawn. @sigma/node-border turns its whole layer off (the fill too) when an attribute-sized first
 * border is no wider than its antialiasing, about a pixel, so the ring never goes below this.
 */
const RING_MIN_PX = 1.25;
/** The density is measured once the graph has drawn nothing new for this long: never during a zoom or a layout. */
const INK_QUIET_MS = 200;

/**
 * Sigma's label zoom ratio in a framed box, where `scale` is pixels per box unit at the camera's start: the caption is
 * FRAMED_CAPTION units (CAPTION_MIN_PX at least) and its gap FRAMED_GAP units, both following the zoom. Exported for
 * its tests.
 */
export function framedLabelRatio(cameraRatio: number, scale: number): number {
  const caption = Math.max(CAPTION_MIN_PX, (FRAMED_CAPTION * scale) / cameraRatio);
  return FRAMED_LABEL_SIZE / caption;
}

interface EdgeState {
  /** On a lower layer and joined to the selection: drawn at full strength while it lasts. */
  isRaised: boolean;
  isLit: boolean;
  isDimmed: boolean;
  isMatched: boolean;
  isFaded: boolean;
  /** A selected relationship, or the one the keyboard cursor is on: 2px. */
  isPointed: boolean;
}

// shortcut: Sigma 4's constructor ends in a full refresh that indexes and draws every node and edge in one pass (on
// 25,000 edges, about 170 ms), with no option to defer it. This subclass skips refresh while the constructor runs; the
// renderer's swap() runs it in a task of its own, with the draw on the next frame. The flag is read on every call,
// because the constructor binds refresh into its graph handlers. setGraph ends in the same full refresh, which swap()
// skips the same way. Drop this when Sigma can defer its first refresh.
let building = false;
const DeferredSigma = class extends Sigma {
  refresh(...args: Parameters<Sigma["refresh"]>) {
    return building ? this : super.refresh(...args);
  }
} as unknown as typeof Sigma;

// shortcut: Sigma 4.0.6 frames the nodes' extent to the stage at ratio 1, stretching a small graph across it, and has no
// limit on that scale. For a renderer with natural framing on, a graph that would draw at more than NATURAL_SCALE pixels
// per unit both ways (the stage less its padding, which holds the nodes' radii) has its extent widened around its
// middle to the stage's size over NATURAL_SCALE, and Sigma's fit of the node sizes, which would build the extent again
// from the positions, is skipped for that pass: ratio 1 then shows NATURAL_SCALE pixels per unit, on every process
// (each progress frame, each fit). Any other graph is Sigma's to frame, at NATURAL_SCALE or less already. computeNodeExtent and processNodes are private. Drop this when Sigma takes a
// maximum scale
type Extent = { x: [number, number]; y: [number, number] };
type ExtentInternals = {
  getDimensions(): { width: number; height: number };
  getStagePadding(): number;
  internals: { settings: { autoRescaleContent: string } };
};
const sigmaProto = Sigma.prototype as unknown as { computeNodeExtent(this: ExtentInternals): Extent; processNodes(this: ExtentInternals): boolean };
const baseExtent = sigmaProto.computeNodeExtent;
const baseProcessNodes = sigmaProto.processNodes;
const naturalSigmas = new WeakSet<object>();
/** The extent widened to the stage, or null when the graph does not fit inside it both ways. */
const naturalExtent = (sigma: ExtentInternals, extent: Extent): Extent | null => {
  const { width, height } = sigma.getDimensions();
  const pad = sigma.getStagePadding();
  const [roomX, roomY] = [(width - 2 * pad) / NATURAL_SCALE, (height - 2 * pad) / NATURAL_SCALE];
  if (extent.x[1] - extent.x[0] >= roomX || extent.y[1] - extent.y[0] >= roomY) return null;
  const widen = ([low, high]: [number, number], room: number): [number, number] => [(low + high) / 2 - room / 2, (low + high) / 2 + room / 2];
  return { x: widen(extent.x, roomX), y: widen(extent.y, roomY) };
};
Object.defineProperty(DeferredSigma.prototype, "computeNodeExtent", {
  value: function computeNodeExtent(this: ExtentInternals): Extent {
    const extent = baseExtent.call(this);
    return (naturalSigmas.has(this) && naturalExtent(this, extent)) || extent;
  },
  writable: true,
  configurable: true,
});
Object.defineProperty(DeferredSigma.prototype, "processNodes", {
  value: function processNodes(this: ExtentInternals) {
    const settings = this.internals.settings;
    const content = settings.autoRescaleContent;
    if (naturalSigmas.has(this) && naturalExtent(this, baseExtent.call(this))) settings.autoRescaleContent = "positions";
    try {
      return baseProcessNodes.call(this);
    } finally {
      settings.autoRescaleContent = content;
    }
  },
  writable: true,
  configurable: true,
});

// shortcut: Sigma 4 evaluates every edge's styles again on each full refresh (on 36,004 edges, about 150 to 300 ms of
// it), also when the edge's attributes and state are the same objects as last time, as after a layout, which moves the
// nodes only. Sigma replaces an attribute or state object on a change, so the same pair (and the same declaration)
// gives the same display data: reused here. Sound while the edge styles read no graph state, edges carry no labels
// and no edge reducer is set (each checked below). Drop this when Sigma caches its style evaluation itself.
type SigmaEdgeInternals = {
  internals: { graph: MultiDirectedGraph; edgeDataCache: Record<string, Record<string, unknown>>; edgesWithForcedLabels: Set<string> };
  stateManager: { getEdgeState(key: string): object };
  stylesDeclaration: { edges: unknown };
  itemBuckets: { edges: Map<string, unknown> };
  edgeReducer?: unknown;
};
const baseAddEdge = (Sigma.prototype as unknown as { addEdge(this: SigmaEdgeInternals, key: string): void }).addEdge;
type EdgeStyled = { attrs: object; state: object; styles: unknown; parallel: string; data: Record<string, unknown> };
const edgeStyles = new WeakMap<object, Map<string, EdgeStyled>>();
// The edge's place among its parallel edges, which Sigma updates in the state object in place (the spread follows it)
const parallelOf = (state: object) => {
  const { parallelIndex, parallelCount } = state as { parallelIndex?: number; parallelCount?: number };
  return `${parallelIndex}/${parallelCount}`;
};
Object.defineProperty(DeferredSigma.prototype, "addEdge", {
  value: function addEdge(this: SigmaEdgeInternals, key: string) {
    const attrs = this.internals.graph.getEdgeAttributes(key);
    const state = this.stateManager.getEdgeState(key);
    const styles = this.stylesDeclaration.edges;
    let cache = edgeStyles.get(this);
    if (!cache) edgeStyles.set(this, (cache = new Map()));
    const last = cache.get(key);
    if (last && last.attrs === attrs && last.state === state && last.styles === styles && last.parallel === parallelOf(state) && !this.edgeReducer) {
      const data = { ...last.data };
      this.internals.edgeDataCache[key] = data;
      this.itemBuckets.edges.set(key, data.depth);
      return;
    }
    baseAddEdge.call(this, key);
    // An edge with a forced label is placed in Sigma's label set by the evaluation: always evaluated
    if (this.internals.edgesWithForcedLabels.has(key)) cache.delete(key);
    else cache.set(key, { attrs, state, styles, parallel: parallelOf(state), data: { ...this.internals.edgeDataCache[key] } });
  },
  writable: true,
  configurable: true,
});

/** Builds a Sigma without the first refresh (see DeferredSigma). */
function withoutFirstRefresh<T>(make: () => T): T {
  building = true;
  try {
    return make();
  } finally {
    building = false;
  }
}

/**
 * A Sigma renderer for the result graph. Nodes are a 2px `borderColor` ring over `fillColor`, edges `color`
 * hairlines with arrowheads, labels in the mono family at 500 weight and 11px, all coloured from the attributes
 * paintGraph writes.
 *
 * The selection is node and edge state read by the styles (sigma 4's form of the reducers): the selected node
 * gets the `selection` ring, its relationships the `highlight` colour, and everything not adjacent is dimmed.
 * Styles write into sigma's display data in place, so a layout tick on a large graph stays cheap.
 */
export function createRenderer(first: MultiDirectedGraph, container: HTMLElement, family: string, live: { current: Live }, weight = "500"): Renderer {
  // The graph on show: swap() replaces it, and everything below reads it from here
  let graph = first;
  const palette0 = live.current.palette;
  const sigma = withoutFirstRefresh(
    () =>
      new DeferredSigma(graph, container, {
        primitives: {
          nodes: {
            // A node's `shape` attribute picks one, by the name Sigma gives it (applyStyles writes it). The square's corners
            // are rounded a quarter of its size, 2px at 8, as the home page draws them.
            // shortcut: Sigma 4.0.6's diamond adds its corner radius to the distance, which shrinks the diamond and keeps
            // its tips sharp, so the tips stay sharp here where the home page rounds them by 2; a shape of our own that
            // rounds them would close it. Its triangle does the same, so it is sharp too
            shapes: [sdfCircle(), sdfSquare({ cornerRadius: 0.25 }), sdfTriangle(), sdfDiamond()],
            // The ring and fill colours are node variables, read from the node attributes paintGraph writes
            variables: {
              borderColor: { type: "color", default: palette0.other },
              fillColor: { type: "color", default: palette0.background },
              // The ring's width in pixels: 2, or in a framed box the home page's stroke scaled with the box and zoom
              ringWidth: { type: "number", default: RING },
            },
            // A 2px ring in the category colour over the composited fill
            layers: [
              layerBorder({
                borders: [
                  { size: { attribute: "ringWidth" }, mode: "pixels", color: { attribute: "borderColor" } },
                  { size: 0, fill: true, color: { attribute: "fillColor" } },
                ],
              }),
            ],
            label: {
              margin: LABEL_MARGIN,
              font: { family, weight, size: LABEL_SIZE },
              // In a framed box, captions and their gap scale with the box as SVG text does: the gap is FRAMED_GAP units
              // and the caption FRAMED_CAPTION (labelSize below makes up the difference). Otherwise 1, Sigma's own
              zoomToLabelSizeRatioFunction: (ratio: number): number => (box === null ? 1 : framedLabelRatio(ratio, boxScale())),
            },
          },
          edges: {
            paths: [pathLine(), pathCurved(), pathLoop()],
            // No default head: Sigma reads an edge's "none" as "the default", so each edge's `head` attribute decides
            extremities: [extremityArrow()],
            layers: [layerPlain()],
          },
          // The lower layer (2.5D) draws first, under every other node and relationship
          depthLayers: ["backgroundEdges", "backgroundNodes", "edges", "topEdges", "nodes", "topNodes"],
        },
        // labelSide "auto" leaves the label to sigma's grid; "off" is a caption taken off (`captions` false)
        customNodeState: {
          isSelected: false,
          isCursor: false,
          isDimmed: false,
          isMatched: false,
          isFaded: false,
          isFramed: false,
          isRaised: false,
          labelSide: "auto" as LabelSide | "auto" | "off",
        },
        customEdgeState: { isRaised: false, isLit: false, isDimmed: false, isMatched: false, isFaded: false, isPointed: false },
        styles: {
          nodes: {
            x: { attribute: "x" },
            y: { attribute: "y" },
            shape: { attribute: "shape", defaultValue: "circle" },
            ringWidth: {
              whenState: "isMatched",
              then: { attribute: "litRingWidth", defaultValue: RING },
              else: { attribute: "ringWidth", defaultValue: RING },
            },
            // The keyboard cursor's node is drawn larger (applyStyles writes cursorSize); the size the layout reads stays.
            // In a framed box a node is drawn half its ring larger, so the ring is centred on its edge (framedSize)
            size: {
              whenState: "isCursor",
              then: { attribute: "cursorSize", defaultValue: 7.5 },
              else: {
                whenState: "isFramed",
                then: { whenState: "isMatched", then: { attribute: "framedLitSize", defaultValue: 5 }, else: { attribute: "framedSize", defaultValue: 5 } },
                // Shrunk for a dense graph (inkSize, the density's): the size the layout reads stays
                else: { whenData: "inkSize", then: { attribute: "inkSize" }, else: { attribute: "size", defaultValue: 5 } },
              },
            },
            color: { attribute: "color" },
            // Every state-dependent value is a state conditional over attributes, never a function: Sigma treats a
            // function as reading graph state and re-styles all 25,000 elements of a 5,000-node graph on each zoom
            // The keyboard cursor's own mark comes first, also on a selected node: its ring in the focus colour. (A wider
            // ring is not declarative here: @sigma/node-border 4.0.0 draws an attribute-sized border at its own width.)
            borderColor: {
              whenState: "isCursor",
              then: { attribute: "cursorColor" },
              else: {
                whenState: "isSelected",
                then: { attribute: "selectionColor" },
                else: { whenState: "isDimmed", then: { attribute: "dimBorderColor" }, else: { attribute: "borderColor" } },
              },
            },
            fillColor: { whenState: "isDimmed", then: { attribute: "dimFillColor" }, else: { attribute: "fillColor" } },
            label: { attribute: "label" },
            // Captions: a dimmed one stays dimmed (the search or a hover, as 0.3.0), a match lights its own, and a faded
            // one fades by its colour (Sigma's node opacity leaves the label alone), except the keyboard cursor's and the
            // selection's, which never fade: their marks stay readable (WCAG 2.4.7)
            // A node on the lower layer (2.5D) fades its caption as a match fades one, until the selection raises it
            labelColor: {
              whenData: "background",
              then: { whenState: "isRaised", then: { attribute: "labelColor" }, else: { attribute: "fadeLabelColor" } },
              else: {
                whenState: "isDimmed",
                then: { attribute: "dimLabelColor" },
                else: {
                  whenState: "isMatched",
                  then: { attribute: "matchLabelColor" },
                  else: {
                    whenState: "isFaded",
                    then: {
                      whenState: "isCursor",
                      then: { attribute: "labelColor" },
                      else: { whenState: "isSelected", then: { attribute: "labelColor" }, else: { attribute: "fadeLabelColor" } },
                    },
                    else: { attribute: "labelColor" },
                  },
                },
              },
            },
            opacity: {
              // The lower layer draws at its own opacity (kosmeo's, 0.25 by default) until the selection raises the node
              whenData: "background",
              then: { whenState: "isRaised", then: 1, else: { attribute: "layerOpacity", defaultValue: 0.25 } },
              else: { whenState: "isCursor", then: 1, else: { whenState: "isSelected", then: 1, else: { whenState: "isFaded", then: FADED, else: 1 } } },
            },
            labelSize: { whenState: "isFramed", then: FRAMED_LABEL_SIZE, else: LABEL_SIZE },
            // A framed caption on a backing in the stage colour (paintGraph), as the home page's captions are; a caption
            // faded outside a match has none, so a match's relationship running behind it still shows
            labelBackgroundColor: {
              whenState: "isFramed",
              then: { whenState: "isFaded", then: "rgba(0, 0, 0, 0)", else: { attribute: "labelBackground" } },
            },
            labelBackgroundPadding: { whenState: "isFramed", then: LABEL_BACKING_PX },
            labelFont: family,
            visibility: { whenState: "isHidden", then: "hidden", else: "visible" },
            // The hovered, selected and cursor node always show theirs; with the captions on, a framed box shows every
            // caption, on the right, as the home page draws them
            labelVisibility: {
              whenState: "isHovered",
              then: "visible",
              else: {
                whenState: "isSelected",
                then: "visible",
                else: {
                  whenState: "isCursor",
                  then: "visible",
                  else: {
                    whenState: { labelSide: "off" },
                    then: "hidden",
                    else: {
                      whenState: "isFramed",
                      then: "visible",
                      else: {
                        whenState: { labelSide: "auto" },
                        // Where sigma's grid picks the labels, a match's nodes keep theirs until they are placed
                        then: { whenState: "isMatched", then: "visible", else: "auto" },
                        else: { whenState: { labelSide: "none" }, then: "hidden", else: "visible" },
                      },
                    },
                  },
                },
              },
            },
            labelPosition: {
              whenState: "isFramed",
              then: "right",
              else: {
                whenState: { labelSide: "left" },
                then: "left",
                else: {
                  whenState: { labelSide: "above" },
                  then: "above",
                  else: { whenState: { labelSide: "below" }, then: "below", else: "right" },
                },
              },
            },
            depth: {
              whenData: "background",
              then: { whenState: "isRaised", then: "nodes", else: "backgroundNodes" },
              else: {
                whenState: "isHovered",
                then: "topNodes",
                else: { whenState: "isSelected", then: "topNodes", else: { whenState: "isCursor", then: "topNodes", else: "nodes" } },
              },
            },
            cursor: "pointer",
          },
          edges: {
            // A match's edges are 2px, as the home page draws them; so is a selected relationship or the cursor's. In a
            // framed box both are the home page's strokes in box units, scaled with the box and zoom (sizeRings)
            size: {
              whenState: "isMatched",
              then: { attribute: "litEdgeWidth", defaultValue: LIT_EDGE },
              else: {
                whenState: "isPointed",
                then: { attribute: "litEdgeWidth", defaultValue: LIT_EDGE },
                else: { attribute: "edgeWidth", defaultValue: EDGE },
              },
            },
            color: {
              whenState: "isMatched",
              then: { attribute: "matchColor" },
              else: {
                whenState: "isLit",
                then: { attribute: "litColor" },
                else: { whenState: "isDimmed", then: { attribute: "dimColor" }, else: { attribute: "color" } },
              },
            },
            opacity: {
              whenData: "background",
              then: { whenState: "isRaised", then: 1, else: { attribute: "layerOpacity", defaultValue: 0.25 } },
              // The density's alpha (inkAlpha), except on a lit, matched or pointed relationship, which stays whole
              else: {
                whenState: "isFaded",
                then: FADED,
                else: {
                  whenState: "isLit",
                  then: 1,
                  else: { whenState: "isMatched", then: 1, else: { whenState: "isPointed", then: 1, else: { attribute: "inkAlpha", defaultValue: 1 } } },
                },
              },
            },
            path: "straight",
            parallelPath: "curved",
            selfLoopPath: "loop",
            head: { attribute: "head", defaultValue: "arrow" },
            visibility: { whenState: "isHidden", then: "hidden", else: "visible" },
            depth: {
              whenData: "background",
              then: { whenState: "isRaised", then: "edges", else: "backgroundEdges" },
              else: { whenState: "isMatched", then: "topEdges", else: { whenState: "isLit", then: "topEdges", else: "edges" } },
            },
            // Shown only where Sigma picks relationships (a view with onSelect, a menu or a double click)
            cursor: "pointer",
          },
        },
        settings: {
          stagePadding: STAGE_PADDING,
          // The gestures' edge picking, from the start: a setting changed later refreshes every node and edge (at 9,001
          // nodes and 36,004 edges, 150 ms)
          edgePickingPadding: EDGE_PICKING_PADDING,
          // A container without a size yet (a hidden tab) is not an error; the renderer sizes itself on resize
          allowInvalidContainer: true,
          // Sizes are pixels on screen, as nodeSize() means them
          itemSizesReference: "screen",
          // Frame the nodes; placed labels keep inside the stage on their own, so the framing never depends on them
          autoRescaleContent: "nodes",
          renderEdgeLabels: false,
          enableEdgeEvents: false,
          // A dropped node stays where it lands; the view pins it
          enableNodeDrag: true,
          // Reduced motion: a zoom, the glide after a drag and a double-click zoom all happen at once
          ...(prefersReducedMotion() ? { zoomDuration: 0, inertiaDuration: 0, doubleClickZoomingDuration: 0 } : { zoomDuration: ZOOM_DURATION }),
        },
      }),
  );

  // The box framed, or null: read by the label zoom above, through boxScale
  let box: { width: number; height: number } | null = null;
  /** Pixels per box unit at the camera's start, as an SVG with the box as its viewBox ("meet") draws it. */
  const boxScale = (): number => {
    if (box === null) return 1;
    const { width, height }: { width: number; height: number } = sigma.getDimensions();
    return Math.min(width / box.width, height / box.height) || 1;
  };
  const padding0 = sigma.getSetting("stagePadding");
  const sizes0 = sigma.getSetting("itemSizesReference");
  const zoom0 = sigma.getSetting("zoomToSizeRatioFunction");
  // In a framed box, sizes follow the zoom linearly, as an SVG's do (Sigma's own rule grows them by its square root)
  const linear = (ratio: number) => ratio;

  let selected: string | null = null;
  let shown: Emphasis = {};
  let hovered: string | null = null;
  // The hovered node the states show (painted with nothing selected and no cursor), for a move to the next node. A
  // move writes only two neighbourhoods, so a node added to the shown graph object needs a paint() or a swap() first
  let painted: string | null = null;
  // A leave waits a microtask: Sigma reports a move from node to node as a leave and an enter in one event
  let leaving = false;
  let cursor: string | null = null;
  // The relationship of the cursor node the cursor is on, or null
  let cursorEdge: string | null = null;
  // Every state is clear: nothing selected, hovered, highlighted or hidden
  let blank = true;
  let wasHidden: ReadonlySet<string> = new Set();
  /** An id the graph has as an edge and not as a node: a relationship. */
  const edgeOnly = (id: string | null) => id !== null && !graph.hasNode(id) && graph.hasEdge(id);
  const paint = () => {
    const sel = new Set([...(shown.many ?? []), ...(selected === null ? [] : [selected])].filter((n) => graph.hasNode(n)));
    // The relationships drawn 2px and lit with their ends: a selected one, and the one the cursor is on
    const onEdges = new Set([...(edgeOnly(selected) ? [selected!] : []), ...(cursorEdge !== null && graph.hasEdge(cursorEdge) ? [cursorEdge] : [])]);
    const onCursorEdge = cursorEdge !== null && onEdges.has(cursorEdge);
    // The keyboard cursor lights its neighbourhood as a hover does, also next to a selection; the hover only without
    // both. On a relationship, the cursor lights that one instead
    const hoverable = sel.size === 0 && onEdges.size === 0;
    const pointed = cursor !== null && graph.hasNode(cursor) ? cursor : hoverable && hovered !== null && graph.hasNode(hovered) ? hovered : null;
    painted = pointed !== null && pointed === hovered && pointed !== cursor ? pointed : null;
    const hood = pointed === null || (pointed === cursor && onCursorEdge) ? null : pointed;
    // On a relationship the cursor takes over what is lit, also next to a selection, which keeps its ring: else the
    // selected node's other relationships would be lit beside it, 1px narrower only
    const lighting = onCursorEdge ? [] : [...sel];
    const focus = sel.size > 0 || hood !== null || onEdges.size > 0 ? new Set([...lighting, ...(hood === null ? [] : [hood])]) : null;
    const lit = shown.lit ?? null;
    const hidden = shown.hidden ?? new Set<string>();
    const match = shown.match ?? null;
    const faded = shown.faded ?? null;
    const hiddenEdges = shown.hiddenEdges ?? new Set<string>();
    const plain = focus === null && lit === null && hidden.size === 0 && match === null && faded === null && hiddenEdges.size === 0;
    if (plain && blank) return;
    blank = plain;
    // The selection raises its lower-layer neighbours (2.5D); a hover raises nothing
    const raised = raisedOf(graph, edgeOnly(selected) ? [...sel, selected!] : sel);
    const near = { nodes: new Set<string>(), edges: new Set<string>() };
    for (const node of focus ?? []) {
      const hood = neighbourhood(graph, node);
      hood.nodes.forEach((n) => near.nodes.add(n));
      hood.edges.forEach((e) => near.edges.add(e));
    }
    for (const edge of onEdges) {
      near.edges.add(edge);
      near.nodes.add(graph.source(edge));
      near.nodes.add(graph.target(edge));
    }
    graph.forEachNode((node) => {
      sigma.setNodeState(node, {
        isRaised: raised.nodes.has(node),
        isSelected: sel.has(node),
        isCursor: node === cursor,
        // A highlight decides what is dimmed; the selection still rings its nodes (isSelected). The selection or a
        // hover never dims a match (a path's middle is far from both ends): only the search does, as GraphView's match says
        isDimmed: lit !== null ? !lit.has(node) : focus !== null && !near.nodes.has(node) && !match?.nodes.has(node),
        isHidden: hidden.has(node),
        isMatched: match !== null && match.nodes.has(node),
        isFaded: (match !== null && !match.nodes.has(node)) || (faded !== null && faded.nodes.has(node)),
      });
    });
    graph.forEachEdge((edge, _attrs, source, target) => {
      const on = near.edges.has(edge);
      const dimmed = lit !== null ? !(lit.has(source) && lit.has(target)) : focus !== null && !on && !match?.edges.has(edge);
      const state: EdgeState & { isHidden: boolean } = {
        isRaised: raised.edges.has(edge),
        // A selected node's relationship stays lit only between two highlighted nodes
        isLit: on && !dimmed,
        isDimmed: dimmed,
        isHidden: hidden.has(source) || hidden.has(target) || hiddenEdges.has(edge),
        isMatched: match !== null && match.edges.has(edge),
        isFaded: (match !== null && !match.edges.has(edge)) || (faded !== null && faded.edges.has(edge)),
        isPointed: onEdges.has(edge),
      };
      sigma.setEdgeState(edge, state);
    });
    // Hidden labels give their room back; a swap at the same size changes the room too
    if (hidden.size !== wasHidden.size || [...hidden].some((n) => !wasHidden.has(n))) {
      wasHidden = new Set(hidden);
      schedule();
    }
  };
  const select = (id: string | null, emphasis: Emphasis = {}) => {
    selected = id;
    // A new match changes which labels are placed first
    const rematch = (shown.match?.nodes ?? null) !== (emphasis.match?.nodes ?? null);
    shown = emphasis;
    paint();
    if (rematch) schedule();
  };
  // Hovering a node lights its neighbourhood, unless a selection or the keyboard cursor is there (then it changes
  // nothing); an id the graph does not have is ignored, as paint() ignores it
  const has = (id: string | null) => id !== null && (graph.hasNode(id) || graph.hasEdge(id));
  const anyHas = (ids: Iterable<string> = []) => {
    for (const id of ids) if (graph.hasNode(id)) return true;
    return false;
  };
  const hoverOnly = () => !has(selected) && !anyHas(shown.many) && !has(cursor);
  /**
   * From one hovered node to the next: every node and edge outside both neighbourhoods keeps its state (dimmed by
   * the hover, or by the highlight either way), so only the two neighbourhoods are written. On 20,000 nodes this is
   * the difference between a few dozen state writes and a full repaint per node crossed.
   */
  const moveHover = (from: string, to: string) => {
    const old = neighbourhood(graph, from);
    const near = neighbourhood(graph, to);
    const lit = shown.lit ?? null;
    const match = shown.match ?? null;
    for (const node of new Set([...old.nodes, ...near.nodes])) {
      sigma.setNodeState(node, { isDimmed: lit !== null ? !lit.has(node) : !near.nodes.has(node) && !match?.nodes.has(node) });
    }
    for (const edge of new Set([...old.edges, ...near.edges])) {
      const on = near.edges.has(edge);
      const dimmed = lit !== null ? !(lit.has(graph.source(edge)) && lit.has(graph.target(edge))) : !on && !match?.edges.has(edge);
      sigma.setEdgeState(edge, { isLit: on && !dimmed, isDimmed: dimmed });
    }
    painted = to;
  };
  const hover = (node: string | null) => {
    hovered = node;
    if (!hoverOnly()) return;
    if (node === null) {
      if (leaving) return;
      leaving = true;
      queueMicrotask(() => {
        leaving = false;
        if (hovered === null && hoverOnly()) paint();
      });
      return;
    }
    // Left and entered again in one event: nothing changed
    if (painted === node) return;
    if (painted !== null && graph.hasNode(painted) && graph.hasNode(node)) moveHover(painted, node);
    else paint();
  };
  // A node on the lower layer is not there for the pointer until the selection raises it
  const pickable = (node: string) => !graph.getNodeAttribute(node, "background") || sigma.getNodeState(node).isRaised;
  sigma.on("enterNode", ({ node }) => hover(pickable(node) ? node : null));
  sigma.on("leaveNode", () => hover(null));

  // Label placement: text widths measured once per label, in the label font
  const textWidth = textMeasure(family, weight);

  let placing = false;
  // What the node states show: the captions on (every node starts "auto"), or off ("off" on every node)
  let captioned = true;
  // Above PLACED_LABELS_MAX nodes: the match's nodes, whose labels are placed there
  let sided: string[] = [];
  const all = () => graph.order <= PLACED_LABELS_MAX;
  // Placed in the frame after a move. Placing inside Sigma's own frame (its beforeRender event) was tried: the mere
  // listener made a 5,000-node pan's 95th percentile frame 5 times slower, so the labels may trail a move by a frame
  let frame = 0;
  const place = () => {
    frame = 0;
    if (!placing || !captioned) return;
    const { width, height } = sigma.getDimensions();
    const items: (LabelItem & { degree: number })[] = [];
    // Each node's centre on screen, read once
    const at = new Map<string, { x: number; y: number }>();
    const point = (node: string, attrs = graph.getNodeAttributes(node)) => {
      let p = at.get(node);
      if (!p) at.set(node, (p = sigma.graphToViewport({ x: attrs.x as number, y: attrs.y as number })));
      return p;
    };
    const match = shown.match ?? null;
    const nodes = all() ? graph.nodes() : [...(match?.nodes ?? [])].filter((node) => graph.hasNode(node));
    for (const node of nodes) {
      const attrs = graph.getNodeAttributes(node);
      const data = sigma.getNodeDisplayData(node);
      if (!data || typeof attrs.label !== "string" || attrs.label === "" || sigma.getNodeState(node).isHidden) continue;
      const p = point(node, attrs);
      // Labels and their boxes are horizontal: a square's side and a diamond's tip both sit at its drawn size
      const keep = match?.nodes.has(node) ?? false;
      items.push({ id: node, x: p.x, y: p.y, r: sigma.scaleSize(data.size), width: textWidth(attrs.label), degree: graph.degree(node), keep });
    }
    // A lit path's nodes (the match) keep their labels first, then the larger nodes, then the busier ones, then a stable
    // order (the fit uses the same, run before any path is lit)
    items.sort(litFirst(match?.nodes));
    // The drawn edges as straight segments: a caption takes a side no edge crosses where it has one
    const edges: [number, number, number, number][] = [];
    // Past EDGE_AWARE_MAX the placement doesn't look at them
    if (items.length <= EDGE_AWARE_MAX)
      for (const edge of all() ? graph.edges() : [...(match?.edges ?? [])].filter((e) => graph.hasEdge(e))) {
        const [source, target] = graph.extremities(edge);
        if (source === target || (sigma.getEdgeState(edge) as { isHidden?: boolean }).isHidden) continue;
        const s = point(source);
        const t = point(target);
        edges.push([s.x, s.y, t.x, t.y]);
      }
    // A ring's centre is fitted to all of its nodes: a part of them is placed as any other layout
    const sides = placeLabels(live.current.radial && all() ? radialSides(items, (id) => sigma.getNodeState(id).labelSide) : items, {
      width,
      height,
      textHeight: LABEL_BOX,
      margin: LABEL_MARGIN,
      gap: LABEL_GAP,
      obstacles: live.current.obstacles,
      edges,
    });
    const put = (node: string, side: LabelSide | "auto") => {
      if (graph.hasNode(node) && sigma.getNodeState(node).labelSide !== side) sigma.setNodeState(node, { labelSide: side });
    };
    // The last match's labels go back to the grid
    for (const node of sided) if (!match?.nodes.has(node)) put(node, "auto");
    sided = all() ? [] : nodes;
    for (const node of nodes) put(node, sides.get(node) ?? "none");
  };
  const schedule = () => {
    recaption();
    // A large graph without a match has nothing to place, so a pan over it asks for no frame
    if (placing && captioned && frame === 0 && (all() || shown.match || sided.length > 0)) frame = requestAnimationFrame(place);
  };
  const camera = sigma.getCamera();
  camera.on("updated", schedule);
  sigma.on("resize", schedule);
  // Sigma drops its own listeners on kill; the camera's is this module's to remove
  sigma.on("kill", () => {
    placing = false;
    cancelAnimationFrame(frame);
    camera.removeListener("updated", schedule);
  });

  const autoSides = () => {
    sided = [];
    const side = captioned ? "auto" : "off";
    graph.forEachNode((node) => {
      if (sigma.getNodeState(node).labelSide !== side) sigma.setNodeState(node, { labelSide: side });
    });
  };
  // Brings the node states in line with `captions`, after a change
  const recaption = () => {
    if (captioned === (live.current.captions !== false)) return;
    captioned = !captioned;
    autoSides();
  };

  const placeLabelsSwitch = (on: boolean) => {
    // A framed box shows every caption on the right: nothing to place
    placing = on && box === null;
    if (!placing || !all()) autoSides();
    schedule();
  };

  const swap = (next: MultiDirectedGraph) => {
    if (next !== graph) {
      graph = next;
      selected = null;
      shown = {};
      cursor = null;
      cursorEdge = null;
      withoutFirstRefresh(() => sigma.setGraph(next));
      // The last graph's edge styles are of no use to this one
      edgeStyles.delete(sigma);
      // The pointer still rests on a hovered node the next graph has: it stays lit, as Sigma keeps it hovered. One the
      // next graph lacks, Sigma drops from its hover with the node's state
      if (hovered !== null && !next.hasNode(hovered)) hovered = null;
      // shortcut: Sigma 4.0.6's setGraph leaves its edge-group index and its drag helper (both private) on the last
      // graph, so parallel edges and drags would read that one; a drag under way would move the new graph's node with
      // that id. Each is guarded, as a later 4.x may rename them. Drop these lines once setGraph moves them itself
      const own = sigma as unknown as {
        edgeGroups?: { graph: MultiDirectedGraph };
        internals?: { dragManager?: { graph: MultiDirectedGraph; clear?(): void } };
      };
      if (own.edgeGroups) own.edgeGroups.graph = next;
      const drag = own.internals?.dragManager;
      if (drag) {
        drag.clear?.();
        drag.graph = next;
      }
      // Sigma keeps the states of the ids both graphs have: every node and edge state is written again, and the label
      // sides start from sigma's grid, as on a new renderer, until they are placed for this graph
      blank = false;
      paint();
      autoSides();
      ringsAt = 0;
      litAt = 0;
      edgesAt = 0;
      clearTimeout(inkTimer);
      inkTimer = 0;
    }
    recaption();
    camera.cancelAnimation();
    camera.setState({ x: 0.5, y: 0.5, ratio: 1, angle: 0 });
    sigma.setCustomBBox(null);
    // The refresh the constructor and setGraph left out: everything indexed now, drawn on the next frame
    sigma.refresh({ schedule: true });
    undrawn = true;
  };

  const frameBox = (next: { width: number; height: number } | null) => {
    box = next;
    const padding = next ? 0 : padding0;
    const sizes = next ? "positions" : sizes0;
    // Only a change: a setting change refreshes every node and edge
    if (sigma.getSetting("stagePadding") !== padding) sigma.setSetting("stagePadding", padding);
    if (sigma.getSetting("itemSizesReference") !== sizes) sigma.setSetting("itemSizesReference", sizes);
    const zoom = next ? linear : zoom0;
    if (sigma.getSetting("zoomToSizeRatioFunction") !== zoom) sigma.setSetting("zoomToSizeRatioFunction", zoom);
    graph.forEachNode((node) => {
      if (sigma.getNodeState(node).isFramed !== (next !== null)) sigma.setNodeState(node, { isFramed: next !== null });
    });
    if (next) {
      placing = false;
      cancelAnimationFrame(frame);
      frame = 0;
    }
    // After the frame Sigma has scheduled: a graph just swapped in is not indexed yet, and Sigma refuses to repaint
    // its nodes before that
    ringsSoon();
  };

  // The rings and relationships in a framed box: the home page's strokes in box units, scaled with the box and the zoom,
  // written on each camera move and resize. Outside a box nothing is written: every ring is RING, every relationship
  // EDGE (LIT_EDGE lit) px
  // shortcut: one attribute write per node and edge and frame while the camera moves, fine for a sample-sized graph; a large
  // framed graph would want this as a program uniform, which @sigma/node-border 4.0.0 does not offer
  // The widths last written; 0 is none
  let ringsAt = 0;
  let litAt = 0;
  // The relationships' plain width last written, the lit one being twice it
  let edgesAt = 0;
  let ringsFrame = 0;
  // shortcut: Sigma 4.0.6 drops its program indices on a full refresh (a state or setting change, a swap) until its next
  // process, and an attribute write hinted as paint only throws "can't be repaint" in between; the pending process is
  // private. Read guarded: a later 4.x that renames it writes at once again. Drop this when Sigma reindexes such a write
  // shortcut: a private field, so sigma is pinned to 4.0.6; graph.spec's "density waits" test fails if a new sigma renames it
  const unprocessed = () => {
    const pending = (sigma as unknown as { pendingProcess?: string }).pendingProcess;
    return pending !== undefined && pending !== "none";
  };
  const sizeRings = () => {
    ringsFrame = 0;
    if (unprocessed()) return ringsSoon();
    if (box === null) {
      if (edgesAt !== 0) {
        edgesAt = 0;
        graph.updateEachEdgeAttributes(
          (_edge, attrs) => {
            const rest = { ...attrs };
            delete rest.edgeWidth;
            delete rest.litEdgeWidth;
            // A derived relationship keeps its share of the plain width
            return attrs.derived === true ? { ...rest, edgeWidth: DERIVED_SIZE * EDGE } : rest;
          },
          { attributes: ["edgeWidth", "litEdgeWidth"] },
        );
      }
      if (ringsAt === 0) return;
      ringsAt = 0;
      litAt = 0;
      graph.updateEachNodeAttributes(
        (_node, attrs) => {
          const rest = { ...attrs };
          delete rest.ringWidth;
          delete rest.litRingWidth;
          return rest;
        },
        { attributes: ["ringWidth", "litRingWidth"] },
      );
      return;
    }
    const perUnit = boxScale() / camera.getState().ratio;
    if (EDGE * perUnit !== edgesAt) {
      edgesAt = EDGE * perUnit;
      graph.updateEachEdgeAttributes(
        (_edge, attrs) => ({
          ...attrs,
          edgeWidth: (attrs.derived === true ? DERIVED_SIZE : 1) * EDGE * perUnit,
          litEdgeWidth: LIT_EDGE * perUnit,
        }),
        { attributes: ["edgeWidth", "litEdgeWidth"] },
      );
    }
    const ring = Math.max(RING_MIN_PX, FRAMED_RING * perUnit);
    const lit = Math.max(RING_MIN_PX, FRAMED_LIT_RING * perUnit);
    if (ring === ringsAt && lit === litAt) return;
    ringsAt = ring;
    litAt = lit;
    graph.updateEachNodeAttributes((_node, attrs) => ({ ...attrs, ringWidth: ring, litRingWidth: lit }), { attributes: ["ringWidth", "litRingWidth"] });
  };
  // On the next frame, never inside a camera update: swap() resets the camera before Sigma has indexed the next
  // graph, and a write then makes Sigma throw "node can't be repaint"
  const ringsSoon = () => void (ringsFrame ||= requestAnimationFrame(sizeRings));
  camera.on("updated", ringsSoon);
  sigma.on("resize", ringsSoon);
  sigma.on("kill", () => {
    cancelAnimationFrame(ringsFrame);
    camera.removeListener("updated", ringsSoon);
  });

  // The density (density.ts): the edges' alpha and the nodes' drawn size from what is on screen, measured once the
  // drawing is still, and written only where a value changed (an alpha step, a new size)
  let inked: Drawing = { edgeAlpha: 1, edgeTint: false, nodeScale: 1, edgesOnMove: "shown", coverage: 0, medianEdge: 0, spacing: 0 };
  let inkTimer: ReturnType<typeof setTimeout> | 0 = 0;
  const ink = () => {
    inkTimer = 0;
    if (undrawn || graph.order === 0) return;
    if (unprocessed()) return inkSoon();
    const look = live.current.density ?? {};
    const { width, height } = sigma.getDimensions();
    const at = new Map<string, { x: number; y: number }>();
    // A graph Sigma has not indexed yet (just swapped in) has no display data, and refuses writes: measure it later
    const unindexed = graph.someNode((id) => {
      const data = sigma.getNodeDisplayData(id);
      if (!data) return true;
      if (data.visibility !== "hidden") at.set(id, sigma.framedGraphToViewport({ x: data.x, y: data.y }));
      return false;
    });
    if (unindexed) return inkSoon();
    const segments = new Float64Array(graph.size * 4);
    let k = 0;
    graph.forEachEdge((_edge, _attrs, source, target) => {
      const p = at.get(source);
      const q = at.get(target);
      if (!p || !q || source === target) return;
      segments[k++] = p.x;
      segments[k++] = p.y;
      segments[k++] = q.x;
      segments[k++] = q.y;
    });
    const { coverage, medianEdge } = inkOf(segments.subarray(0, k), width, height);
    const edgeAlpha = chosen(look.edgeAlpha, () => autoAlpha(coverage));
    // How close the nodes on the stage sit: past 3 radii there is room, so the search stops there
    const radius = median(graph.mapNodes((_id, a) => (a.size as number | undefined) ?? 5));
    const onStage: number[] = [];
    for (const { x, y } of at.values()) if (x >= 0 && y >= 0 && x <= width && y <= height) onStage.push(x, y);
    const spacing = spacingOf(Float64Array.from(onStage), 3 * radius);
    // A framed box draws the home page's sizes, as they are
    const nodeScale = box !== null ? 1 : chosen(look.nodeScale, () => autoScale(spacing, radius));
    const hide = hideOnMove(look.edgesOnMove, graph.size);
    inked = { edgeAlpha, edgeTint: false, nodeScale, edgesOnMove: hide ? "hidden" : "shown", coverage, medianEdge, spacing };
    // The floor is a circle's radius: a triangle or diamond at it is drawn as large as that circle (drawnSize), as above it
    const inkSize = (size: number | undefined, shape: NodeShape = "circle") =>
      nodeScale === 1 ? undefined : Math.max(drawnSize(shape, RADIUS_MIN_PX), (size ?? 5) * nodeScale);
    if (graph.someNode((_id, a) => a.inkSize !== inkSize(a.size, a.shape))) {
      graph.updateEachNodeAttributes(
        (_id, a) => {
          const rest = { ...a };
          delete rest.inkSize;
          const size = inkSize(a.size, a.shape);
          return size === undefined ? rest : { ...rest, inkSize: size };
        },
        { attributes: ["inkSize"] },
      );
      relabelSoon();
    }
    if (graph.someEdge((_id, a) => (a.inkAlpha ?? 1) !== inkAlphaOf(a, edgeAlpha)))
      graph.updateEachEdgeAttributes((_id, a) => ({ ...a, inkAlpha: inkAlphaOf(a, edgeAlpha) }), { attributes: ["inkAlpha"] });
    // Last: a new setting clears Sigma's indices until its next full process, and a write before then would throw
    if (sigma.getSetting("hideEdgesOnMove") !== hide) sigma.setSetting("hideEdgesOnMove", hide);
  };
  // Each draw puts the measure off again
  const inkSoon = () => {
    clearTimeout(inkTimer);
    inkTimer = setTimeout(ink, INK_QUIET_MS);
  };
  const relabelSoon = () => schedule();
  sigma.on("afterRender", inkSoon);
  sigma.on("kill", () => clearTimeout(inkTimer));

  let contextLost = false;
  // Set by swap() until Sigma has drawn the graph it took
  let undrawn = false;
  sigma.on("afterRender", () => (undrawn = false));
  sigma.on("webglContextLost", () => (contextLost = true));
  sigma.on("webglContextRestored", () => (contextLost = false));

  const setCursor = (id: string | null, edge: string | null = null) => {
    const on = id === null ? null : edge;
    if (id === cursor && on === cursorEdge) return;
    cursor = id;
    cursorEdge = on;
    paint();
  };

  // Callers see a plain Sigma: the custom states and program variables are this module's business
  return {
    sigma: sigma as unknown as Sigma,
    swap,
    lost: () => contextLost,
    select,
    placeLabels: placeLabelsSwitch,
    relabel: schedule,
    captionWidth: textWidth,
    // A partial refresh of no items indexes nothing and draws at once, framing what swap() indexed; the draw cancels
    // the frame swap() scheduled, so nothing is drawn twice
    drawSwapped: () => void (undrawn && sigma.refresh({ partialGraph: {} })),
    frame: frameBox,
    natural: (on) => {
      if (naturalSigmas.has(sigma) === on) return;
      if (on) naturalSigmas.add(sigma);
      else naturalSigmas.delete(sigma);
      sigma.refresh({ schedule: true });
    },
    cursor: setCursor,
    drawing: () => ({ ...inked }),
    inkPending: () => inkTimer !== 0,
    reink: () => {
      clearTimeout(inkTimer);
      inkTimer = 0;
      ink();
    },
  };
}
