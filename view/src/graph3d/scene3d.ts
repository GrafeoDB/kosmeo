// The three.js scene of the 3D view. GraphView3D loads this module on demand, like the 2D view loads Sigma: three.js
// and the layout worker load only with the 3D view, and a browser without WebGL fails in createScene3D, where the
// view catches it.
import {
  AmbientLight,
  BackSide,
  BufferAttribute,
  BufferGeometry,
  Color,
  DirectionalLight,
  Fog,
  InstancedMesh,
  LineBasicMaterial,
  LineSegments,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshPhongMaterial,
  PerspectiveCamera,
  Raycaster,
  Scene,
  SphereGeometry,
  Spherical,
  Vector2,
  Vector3,
  WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import type { Palette } from "../theme/types.js";
import { revealTarget, type Rect } from "../graph/fit.js";
import { ZOOM_DURATION } from "../graph/motion.js";
import { mixOver } from "../colour/mix.js";
import {
  autoAlpha,
  chosen,
  growCap,
  hideOnMove,
  inkOf,
  median,
  overlapScale,
  SCALE_3D_MAX,
  SPACING_SHARE,
  spacingOf,
  type DensityLook,
  type Drawing,
} from "../graph/density.js";
import { DIM, EDGE_TINT } from "../graph/model.js";
import { applyInk } from "./ink.js";
import { autoLinkDistance, captionPlaces, fitBand, fitDistance, SPHERE_RADIUS, toPositions, type Clearance, type LayoutNode, type Point3 } from "./space.js";
import { startKosmeo3d } from "./kosmeo3d.js";
import { aboveGround, drawGlobe, isBehind } from "./globe.js";
import type { Globe } from "../location/places.js";
import { ranOf, type EngineFailure, type EngineRequest, type LayoutStopped } from "../graph/engine-run.js";
import type { LayerData } from "../graph/layers.js";
import { LAYOUT_CAP_MS } from "../graph/layout.js";
import { isTap, PICK_RADIUS, pickNearest, type ScreenPoint } from "./pick.js";
import { flyStep, look, NOTCH_SECONDS, STEP_MAX_SECONDS, type FlyKeys } from "./fly.js";

/** A node as the scene draws it; GraphView3D reads these from the same graph model the 2D view paints. */
export interface SceneNode {
  id: string;
  label: string;
  /** The 2D view's radius in pixels (5 to 14). */
  size: number;
  /** The ring colour of its category. */
  color: string;
}

/** A hide's lower layer: each node's and each given edge's opacity, 1 on the upper layer, and the derived relationships. */
export interface Faint {
  nodes: Float32Array;
  /** In the order of the edges the scene was made with. */
  edges: Float32Array;
  /** kosmeo's [a, b, via] node index triples: a derived relationship from a to b through the node via, behind. */
  derived: Uint32Array;
}

export interface CameraState {
  position: Point3;
  target: Point3;
  /** How far below the stage's middle the view's middle sits, as a share of the stage's height: the fit's room for floats. */
  lowered: number;
}

export interface Scene3D {
  /** Move the nodes, their edges and labels. Unknown ids are ignored; a node without a position stays where it is. */
  setPositions(positions: Map<string, Point3>): void;
  positions(): Map<string, Point3>;
  /** A hide's lower layer, drawn faint (null: one layer); the selection draws its part of it whole. */
  faint(layers: Faint | null): void;
  /** New colours, captions and background in place: no position or camera changes. */
  paint(nodes: SceneNode[], palette: Palette): void;
  /** Ring the selected nodes, each in a halo: one, several, or (null) none. */
  select(id: string | readonly string[] | null): void;
  /**
   * Light a match, such as the path between the selected nodes: its nodes and relationships (places in `edges`) drawn
   * whole, its relationships in the highlight colour, the rest dimmed; null for none, where the selection lights its own.
   */
  light(match: { nodes: readonly string[]; edges: readonly number[] } | null): void;
  /** Ring the keyboard cursor's node and say its name, or (null) neither. */
  cursor(id: string | null): void;
  /** Where each node in front of the camera is, in canvas pixels; one past the stage's edge is past the canvas's. */
  screen(): Map<string, ScreenPoint>;
  /** Pan, with the view's direction and distance kept, until a node is on the stage and clear of the floats over it. */
  reveal(id: string, ease: boolean): void;
  show(options: { edges: boolean; labels: boolean }): void;
  /** Frame every node; `ease` moves the camera there over a moment instead of at once. */
  fit(ease: boolean): void;
  /** Orbit around the target by these angles (radians). */
  orbit(azimuth: number, polar: number): void;
  /** Move closer (factor below 1) or further away. */
  zoom(factor: number): void;
  camera(): CameraState;
  /** Whether the user moved the camera since the scene started (a drag, the wheel, the keyboard). */
  moved(): boolean;
  /**
   * Fly mode: held keys move the camera, the mouse looks (with pointer lock from a click, or by dragging where there is
   * none), the wheel moves forward and back. Off: orbit, as before. Clicks never select while the pointer is locked.
   */
  fly(on: boolean): void;
  /** A fly key went down or up: forward, back, left, right, or fast (Shift). */
  flyKey(key: keyof FlyKeys, down: boolean): void;
  /** How the drawing adapts to the graph's density; "auto" for every field missing. */
  density(look: DensityLook): void;
  /** What the drawing chose for the graph's density. */
  drawing(): Drawing;
  dispose(): void;
}

/** The camera's vertical field of view, in degrees. */
export const FOV = 50;
/** Up to this many nodes get a caption; a larger cloud has none (they would cover it). */
const LABELS_MAX = 300;
/** The gap between the keyboard cursor's ring and its node, in pixels. */
const RING_GAP = 5;
/** How far beside a hovered name the pointer still counts as on it: across the gap to its node. */
const NAME_REACH = 6;
/** The density is measured once the view has drawn nothing new for this long: never during a drag, an ease or a layout. */
const INK_QUIET_MS = 200;
/** The globe's grid, as a share of the relationships' colour over the background. */
const GRID_INK = 0.3;
/** The halo around the selected node, as a share of its radius. */
const HALO = 1.45;

/** The view's camera eases, damps and lays out in view unless reduced motion is asked for. */
export function createScene3D(
  stage: HTMLElement,
  labelLayer: HTMLElement,
  nodes: SceneNode[],
  edges: [string, string][],
  {
    reducedMotion,
    onPick,
    given,
    globe,
    clearance,
    floats,
    badges,
  }: {
    reducedMotion: boolean;
    /** A tap on a node (null: on the empty space), with the pointer event, whose keys may add the node to the selection. */
    onPick(id: string | null, event?: PointerEvent): void;
    given?: Map<string, Point3>;
    /** The globe the located nodes are on: drawn, and between the camera and what is on its far side. */
    globe?: Globe | null;
    /** What lies over the stage (the tools, the note, the view switch, the buttons, the meter), which the fit keeps clear. */
    clearance?: () => Clearance;
    /** Their boxes in stage pixels, which `reveal` keeps a node clear of, and a badge goes below its node to stay clear of. */
    floats?: () => Rect[];
    /** The layer of the path's badges (each a child with `data-node`), placed over their nodes on each frame. */
    badges?: () => HTMLElement | null;
  },
): Scene3D {
  // Throws without WebGL; nothing is added to the page before it
  const renderer = new WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  const canvas = renderer.domElement;
  canvas.className = "gu-graph3d-canvas";
  stage.append(canvas);

  const scene = new Scene();
  scene.background = new Color();
  const camera = new PerspectiveCamera(FOV, 1, 0.1, 1000);
  camera.position.set(0, 0, 100);
  // Above most of the located nodes, or Greenwich when they are all around the Earth
  if (globe) camera.position.add(new Vector3(...globe.facing).multiplyScalar(500));
  scene.add(new AmbientLight("white", 0.55));
  const sun = new DirectionalLight("white", 0.9);
  sun.position.set(5, 10, 7);
  scene.add(sun);

  const controls = new OrbitControls(camera, canvas);
  controls.enableDamping = !reducedMotion;
  controls.dampingFactor = 0.08;
  controls.zoomSpeed = 0.8;
  let userMoved = false;
  // OrbitControls starts on any press, a tap too: only a camera change while pressed is the user moving it. During an
  // ease the changes are the ease's own, so there only a drag or the wheel (takeCamera) counts, and a tap leaves it
  let pressed = false;
  controls.addEventListener("start", () => {
    pressed = true;
  });
  controls.addEventListener("change", () => {
    if (pressed && !easing) userMoved = true;
  });
  const takeCamera = () => {
    easing = null;
    userMoved = true;
  };
  controls.addEventListener("end", () => {
    pressed = false;
  });

  const index = new Map(nodes.map((n, i) => [n.id, i]));
  const pos = new Float64Array(nodes.length * 3);
  // The scale of a sphere: the layout's link length, or the typical spacing of the given positions
  const unit = given ? spreadOf(given) / Math.cbrt(Math.max(nodes.length, 1)) || 1 : autoLinkDistance(nodes.length);
  // The density's factor (density.ts): larger nodes where the layout spreads them past the link length
  let nodeScale = 1;
  const baseRadiusOf = (i: number) => unit * SPHERE_RADIUS * (nodes[i].size / 8);
  const radiusOf = (i: number) => baseRadiusOf(i) * nodeScale;

  // The background the ink nodes fill towards: one uniform for the node material, set again on a theme change
  const inkBackground = { value: new Color() };
  const sphere = new SphereGeometry(1, 24, 16);
  const nodeMaterial = new MeshPhongMaterial({ color: "white" });
  applyInk(nodeMaterial, inkBackground);
  const mesh = new InstancedMesh(sphere, nodeMaterial, Math.max(nodes.length, 1));
  mesh.count = nodes.length;
  mesh.frustumCulled = false;
  scene.add(mesh);

  const earth = globe ? drawGlobe(globe) : null;
  if (earth) scene.add(earth.ball, earth.grid);

  // The drawn edges, as indices into `edges` (no loops, no unknown ends), and as node index pairs
  const kept = edges.flatMap(([s, t], j) => (s !== t && index.has(s) && index.has(t) ? [j] : []));
  const edgeIds = kept.map((j) => [index.get(edges[j][0])!, index.get(edges[j][1])!]);
  // The pieces a relationship is drawn in: one, or on a globe enough to go round the Earth and not through it
  const pieces = globe ? 16 : 1;
  const vertices = 6 * pieces;
  const edgeGeometry = new BufferGeometry();
  const edgePositions = new BufferAttribute(new Float32Array(edgeIds.length * vertices), 3);
  edgeGeometry.setAttribute("position", edgePositions);
  // Each end's colour: the edge grey, a category's tint, or either dimmed outside the selection
  const edgeColors = new BufferAttribute(new Float32Array(edgeIds.length * vertices), 3);
  edgeGeometry.setAttribute("color", edgeColors);
  // Faded by the density's alpha: drawn after the opaque nodes and writing no depth, so a faint edge never cuts a node
  const edgeMaterial = new LineBasicMaterial({ vertexColors: true, transparent: true, depthWrite: false });
  const lines = new LineSegments(edgeGeometry, edgeMaterial);
  lines.frustumCulled = false;
  scene.add(lines);
  // A hide's derived relationships, the paths through the nodes behind: solid at half the edges' alpha (as in 2D,
  // inkAlphaOf), and shown and hidden with them (a child of theirs)
  const derivedGeometry = new BufferGeometry();
  const derivedMaterial = new LineBasicMaterial({ vertexColors: true, transparent: true, depthWrite: false, opacity: 0.5 });
  const derivedLines = new LineSegments(derivedGeometry, derivedMaterial);
  derivedLines.frustumCulled = false;
  lines.add(derivedLines);
  let derivedIds: [number, number][] = [];
  // The selection's own edges, whole whatever the alpha: transparent as the others are, to be drawn after them
  const litGeometry = new BufferGeometry();
  const litMaterial = new LineBasicMaterial({ transparent: true, depthWrite: false });
  const litLines = new LineSegments(litGeometry, litMaterial);
  litLines.renderOrder = 1;
  litLines.frustumCulled = false;
  scene.add(litLines);
  // Each node's neighbours, for the selection's dimming
  const neighbours = nodes.map(() => [] as number[]);
  const incident = nodes.map(() => [] as number[]);
  edgeIds.forEach(([a, b], k) => {
    neighbours[a].push(b);
    neighbours[b].push(a);
    incident[a].push(k);
    incident[b].push(k);
  });

  // A halo per selected node, from one pool that grows as the selection does
  const haloMaterial = new MeshBasicMaterial({ side: BackSide });
  const halos: Mesh[] = [];
  const haloAt = (k: number) => {
    while (halos.length <= k) {
      const halo = new Mesh(sphere, haloMaterial);
      scene.add(halo);
      halos.push(halo);
    }
    return halos[k];
  };
  haloAt(0).visible = false;
  let selected: number[] = [];
  // A match lit (the path): its nodes, and its relationships as places among the drawn ones
  let match: { nodes: Set<number>; edges: Set<number> } | null = null;
  const drawnAt = new Map(kept.map((j, k) => [j, k]));
  // The lower layer of a hide: each node's and edge's opacity, 1 on the upper layer
  let lower: Faint | null = null;

  // Captions: HTML over the canvas, placed each frame, so they use the interface's mono face
  const labels = nodes.length <= LABELS_MAX ? nodes.map(() => labelLayer.appendChild(document.createElement("span"))) : [];
  // The names shown for one node at a time, in a layer of their own: there above LABELS_MAX nodes and with the captions off
  const nameLayer = document.createElement("div");
  nameLayer.className = "gu-graph3d-labels gu-graph3d-names";
  nameLayer.setAttribute("aria-hidden", "true");
  labelLayer.after(nameLayer);
  const [hoverName, cursorName] = [0, 1].map(() => {
    const span = nameLayer.appendChild(document.createElement("span"));
    span.toggleAttribute("data-selected", true);
    span.style.visibility = "hidden";
    return span;
  });
  let hovered: number | null = null;
  // The keyboard cursor: a ring over the canvas, so a node behind others shows it too
  const ring = nameLayer.appendChild(document.createElement("div"));
  ring.className = "gu-graph3d-cursor";
  ring.hidden = true;
  let cursor: number | null = null;
  // Where the hovered name was drawn, in canvas pixels
  let hoverBox: { left: number; top: number; right: number; bottom: number } | null = null;

  let dirty = true;
  const matrix = new Matrix4();
  // The density: the look asked for, the palette's colours it mixes, what it chose and when it last measured
  let asked: DensityLook = {};
  // The palette's, from the first paint
  let colours = { edge: "gray", background: "black", highlight: "white" };
  let drawn: Drawing = { edgeAlpha: 1, edgeTint: false, nodeScale: 1, edgesOnMove: "shown", depthCue: false, coverage: 0, medianEdge: 0, spacing: 0 };
  let inkDue = true;
  // The spheres' size is measured at the fitted view: on a new layout and on Fit, not after an orbit (which would read
  // as jitter). A zoom leaves it: a sphere's radius and its spacing on screen both scale with the distance
  let sizeDue = true;
  // When the view last drew
  let drewAt = 0;
  let showEdges = true;
  const fog = new Fog("black", 1, 2);
  // Fly mode: the keys held, the graph's size (the speed's scale) and the last frame's time
  let flying = false;
  const keys: FlyKeys = { forward: false, back: false, left: false, right: false, fast: false };
  let extent = unit;
  let lastFrame = 0;

  function place(): void {
    for (let i = 0; i < nodes.length; i++) {
      const r = radiusOf(i);
      matrix.makeScale(r, r, r).setPosition(pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]);
      mesh.setMatrixAt(i, matrix);
    }
    mesh.instanceMatrix.needsUpdate = true;
    mesh.computeBoundingSphere();
    extent = Math.max(2 * (mesh.boundingSphere?.radius ?? 0), unit);
    edgePositions.copyArray(linesBetween(edgeIds));
    edgePositions.needsUpdate = true;
    placeDerived();
    placeHalo();
    placeLit();
    dirty = true;
  }

  const from = new Vector3();
  const to = new Vector3();
  /** The point `t` along the relationship from node a to b: on a globe, over the ground and higher in the middle. */
  function along(a: number, b: number, t: number): Vector3 {
    from.fromArray(pos, a * 3);
    to.fromArray(pos, b * 3);
    if (!globe) return from.lerp(to, t);
    const centre = v.fromArray(globe.centre);
    const height = from.distanceTo(centre) * (1 - t) + to.distanceTo(centre) * t + from.distanceTo(to) * 0.6 * t * (1 - t);
    return from.lerp(to, t).sub(centre).setLength(height).add(centre);
  }

  /** The line segments that draw these relationships, `pieces` each. */
  function linesBetween(pairs: number[][]): Float32Array {
    const at = new Float32Array(pairs.length * vertices);
    pairs.forEach(([a, b], k) => {
      for (let i = 0; i < 2 * pieces; i++) along(a, b, Math.ceil(i / 2) / pieces).toArray(at, k * vertices + i * 3);
    });
    return at;
  }

  /** One colour over the whole of the k-th relationship drawn. */
  function paintLine(colours: Float32Array, k: number, colour: Color): void {
    for (let i = k * vertices; i < (k + 1) * vertices; i += 3) colour.toArray(colours, i);
  }

  /** The derived relationships between their ends. */
  function placeDerived(): void {
    derivedGeometry.setAttribute("position", new BufferAttribute(linesBetween(derivedIds), 3));
  }

  /** The match's relationships, else the selection's, whole and in the highlight colour, over the faded ones. */
  function placeLit(): void {
    const ks = match ? [...match.edges] : [...new Set(selected.flatMap((i) => incident[i]))];
    const at = linesBetween(ks.map((k) => edgeIds[k]));
    litGeometry.setAttribute("position", new BufferAttribute(at, 3));
    litMaterial.color.set(colours.highlight);
  }

  // Mixed colours, a handful per paint
  const mixes = new Map<string, string>();
  const mix = (colour: string, over: string, share: number) => {
    const key = `${colour} ${over} ${share}`;
    let out = mixes.get(key);
    if (out === undefined) mixes.set(key, (out = mixOver(colour, over, share)));
    return out;
  };
  const tmp = new Color();
  /** Whether edges are tinted: asked for, or "auto" with nodes of 2 colours or more. */
  const tints = () => asked.edgeTint !== "off" && nodes.some((n) => n.color !== nodes[0].color);
  /**
   * The nodes' and edges' colours: an edge inside one colour takes it, half into the grey (the tint); outside the
   * selection and its neighbours everything dims to DIM over the background, as in 2D.
   */
  function colour(): void {
    // A match lights its own nodes and the selected ones; else the selection lights its neighbours too
    const lit = match ? new Set([...match.nodes, ...selected]) : selected.length > 0 ? new Set(selected.flatMap((i) => [i, ...neighbours[i]])) : null;
    const whole = (a: number, b: number, k: number) => (match ? match.edges.has(k) : selected.includes(a) || selected.includes(b));
    const tinted = tints();
    // The selection and its neighbours draw whole, a lower layer's too; the rest dims, a lower layer at least to its opacity
    const shade = (colour: string, whole: boolean, opacity = 1) => {
      const alpha = whole ? 1 : Math.min(lit ? DIM : 1, opacity);
      return alpha < 1 ? mix(colour, colours.background, alpha) : colour;
    };
    nodes.forEach((n, i) => mesh.setColorAt(i, tmp.set(shade(n.color, lit?.has(i) ?? false, lower?.nodes[i]))));
    // A caption behind is as faint as its node, unless the selection raises it
    labels.forEach((span, i) => (span.style.opacity = lower && lower.nodes[i] < 1 && !lit?.has(i) ? String(lower.nodes[i]) : ""));
    if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
    edgeIds.forEach(([a, b], k) => {
      const base = tinted && nodes[a].color === nodes[b].color ? mix(nodes[a].color, colours.edge, EDGE_TINT) : colours.edge;
      tmp.set(shade(base, whole(a, b, k), lower?.edges[kept[k]]));
      paintLine(edgeColors.array as Float32Array, k, tmp);
    });
    edgeColors.needsUpdate = true;
    const derived = new Float32Array(derivedIds.length * vertices);
    derivedIds.forEach(([a, b], k) => paintLine(derived, k, tmp.set(shade(colours.edge, !match && (selected.includes(a) || selected.includes(b))))));
    derivedGeometry.setAttribute("color", new BufferAttribute(derived, 3));
    placeLit();
    drawn = { ...drawn, edgeTint: tinted };
    dirty = true;
  }

  /**
   * Measure the density and apply what it chose: the edges' alpha from their ink on screen, the nodes' size from the
   * edges' length in the layout. Changes draw again; nothing changed draws nothing.
   */
  function ink(): void {
    inkDue = false;
    if (nodes.length === 0) return;
    const screen = projected();
    let { nodeScale: scale, spacing, sphereRadius, growCap: cap } = drawn;
    if (sizeDue) {
      sizeDue = false;
      // The drawn spheres on screen at scale 1: the factor keeps most of them from covering a neighbour (overlapScale),
      // and grows them only up to a readable size (growCap)
      const toPixels = canvas.clientHeight / (2 * Math.tan((FOV * Math.PI) / 360));
      const [width, height] = [canvas.clientWidth, canvas.clientHeight];
      const discs: number[] = [];
      const at: number[] = [];
      screen.forEach((p, i) => {
        if (Math.abs(p.depth) >= 1 || p.x < 0 || p.y < 0 || p.x > width || p.y > height) return;
        const r = (baseRadiusOf(i) / Math.max(camera.position.distanceTo(v.set(pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2])), 1e-6)) * toPixels;
        discs.push(p.x, p.y, r);
        at.push(p.x, p.y);
      });
      sphereRadius = median(discs.filter((_, k) => k % 3 === 2));
      const most = growCap(sphereRadius);
      cap = most;
      spacing = spacingOf(Float64Array.from(at), (2 * sphereRadius * SCALE_3D_MAX) / SPACING_SHARE);
      scale = chosen(asked.nodeScale, () => overlapScale(Float64Array.from(discs), most));
    }
    const segments = new Float64Array(edgeIds.length * 4);
    let k = 0;
    for (const [a, b] of edgeIds) {
      const p = screen[a];
      const q = screen[b];
      if (Math.abs(p.depth) >= 1 || Math.abs(q.depth) >= 1) continue;
      segments.set([p.x, p.y, q.x, q.y], k);
      k += 4;
    }
    const { coverage, medianEdge } = inkOf(segments.subarray(0, k), canvas.clientWidth, canvas.clientHeight);
    const edgeAlpha = chosen(asked.edgeAlpha, () => autoAlpha(coverage));
    const hide = hideOnMove(asked.edgesOnMove, edgeIds.length);
    drawn = { ...drawn, edgeAlpha, nodeScale: scale, edgesOnMove: hide ? "hidden" : "shown", coverage, medianEdge, spacing, sphereRadius, growCap: cap };
    if (edgeMaterial.opacity !== edgeAlpha) {
      edgeMaterial.opacity = edgeAlpha;
      derivedMaterial.opacity = edgeAlpha / 2;
      dirty = true;
    }
    if (scale !== nodeScale) {
      nodeScale = scale;
      place();
    }
  }

  function placeHalo(): void {
    for (let k = selected.length; k < halos.length; k++) halos[k].visible = false;
    selected.forEach((i, k) => {
      const halo = haloAt(k);
      const r = radiusOf(i) * HALO;
      halo.visible = true;
      halo.position.set(pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]);
      halo.scale.set(r, r, r);
    });
  }

  const v = new Vector3();
  /**
   * Each node's centre in canvas pixels, and its depth in normalised device coordinates (in view between -1 and 1). A
   * node behind the globe is not in view: it gets no caption and no pointer.
   */
  function projected(): (ScreenPoint & { depth: number })[] {
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    return nodes.map((n, i) => {
      v.fromArray(pos, i * 3);
      const behind = globe ? isBehind(globe, camera.position, v) : false;
      v.project(camera);
      return { id: n.id, x: ((v.x + 1) / 2) * w, y: ((1 - v.y) / 2) * h, depth: behind ? 2 : v.z };
    });
  }

  /** Node i's drawn radius in canvas pixels. */
  function pixelRadius(i: number): number {
    const distance = camera.position.distanceTo(v.set(pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]));
    return (radiusOf(i) / Math.max(distance, 1e-6)) * (canvas.clientHeight / (2 * Math.tan((FOV * Math.PI) / 360)));
  }

  // Caption widths, measured once per text, and again once the mono face has loaded
  let widths: number[] = [];
  void document.fonts?.ready.then(() => {
    widths = [];
    dirty = true;
  });
  /** Captions placed by `captionPlaces`: the cursor's, the hovered and the selected node's always, the rest where they fit inside the canvas. */
  function placeLabels(): void {
    const captioned = labels.length > 0 && !labelLayer.hidden;
    for (const span of labels) span.style.visibility = "hidden";
    for (const span of [hoverName, cursorName]) span.style.visibility = "hidden";
    hoverBox = null;
    // Each forced caption's node and the element that says it, the first to place first; the selected node's is its own
    const forced = new Map<number, HTMLElement>();
    if (captioned) for (const i of selected) forced.set(i, labels[i]);
    if (hovered !== null) forced.set(hovered, hoverName);
    if (cursor !== null) forced.set(cursor, cursorName);
    if (!captioned && forced.size === 0) return;
    for (const [i, span] of forced) if (span.textContent !== nodes[i].label) span.textContent = nodes[i].label;
    const inView = projected()
      .map((p, i) => {
        // With the halo or the ring drawn round it, which would cover a name's first letter
        const r = Math.max(pixelRadius(i) * (selected.includes(i) ? HALO : 1), i === cursor ? pixelRadius(i) + RING_GAP + 1 : 0);
        // A forced caption may wrap, so it is measured as drawn (its line box plus the 3px a one-line caption keeps)
        const name = forced.get(i);
        if (name) return { ...p, i, r, width: name.offsetWidth, height: name.offsetHeight + 3 };
        if (!captioned) return { ...p, i, r };
        widths[i] ||= labels[i].offsetWidth;
        return { ...p, i, r, width: widths[i] };
      })
      .filter((p) => p.depth > -1 && p.depth < 1);
    // Nearest first decides which captions show; a forced one alone needs no order
    if (captioned) inView.sort((a, b) => a.depth - b.depth);
    const order = [cursor, hovered, ...selected].filter((i, k, all) => i !== null && forced.has(i) && all.indexOf(i) === k) as number[];
    for (const c of captionPlaces(inView, canvas.clientWidth, canvas.clientHeight, order)) {
      const span = forced.get(c.i) ?? labels[c.i];
      if (span === hoverName) {
        const half = span.offsetHeight / 2;
        hoverBox = { left: c.left, top: c.y - half, right: c.left + span.offsetWidth, bottom: c.y + half };
      }
      span.style.visibility = "";
      span.style.transform = `translate(${c.left.toFixed(1)}px, ${c.y.toFixed(1)}px) translateY(-50%)`;
    }
  }

  /** The ring round the cursor's node, with the same gap at any size. */
  function placeRing(): void {
    const at = cursor === null ? undefined : projected()[cursor];
    ring.hidden = !at || Math.abs(at.depth) >= 1;
    if (ring.hidden || !at) return;
    const size = 2 * (pixelRadius(cursor!) + RING_GAP);
    ring.style.width = ring.style.height = `${size.toFixed(1)}px`;
    ring.style.transform = `translate(${at.x.toFixed(1)}px, ${at.y.toFixed(1)}px) translate(-50%, -50%)`;
  }

  /** Each path badge over its node's halo, or below it where a float would cover it; hidden for a node out of view. */
  function placeBadges(): void {
    const layer = badges?.();
    if (!layer) return;
    const at = projected();
    const over = floats?.() ?? [];
    for (const badge of Array.from(layer.children) as HTMLElement[]) {
      const i = index.get(badge.dataset.node ?? "");
      const p = i === undefined ? undefined : at[i];
      badge.hidden = !p || Math.abs(p.depth) >= 1;
      if (!p || badge.hidden) continue;
      const r = pixelRadius(i!) * HALO;
      badge.style.left = `${p.x.toFixed(1)}px`;
      badge.style.top = `${(p.y - r).toFixed(1)}px`;
      badge.removeAttribute("data-below");
      const [b, box] = [badge.getBoundingClientRect(), stage.getBoundingClientRect()];
      const [left, top, right, bottom] = [b.left - box.left, b.top - box.top, b.right - box.left, b.bottom - box.top];
      if (over.some((f) => left < f.right && right > f.left && top < f.bottom && bottom > f.top)) {
        badge.style.top = `${(p.y + r).toFixed(1)}px`;
        badge.setAttribute("data-below", "");
      }
    }
  }

  let easing: { from: Vector3; fromTarget: Vector3; to: Vector3; toTarget: Vector3; start: number } | null = null;
  let frame = 0;
  const loop = (now: number) => {
    frame = requestAnimationFrame(loop);
    const seconds = lastFrame ? Math.min((now - lastFrame) / 1000, STEP_MAX_SECONDS) : 0;
    lastFrame = now;
    if (flying && (keys.forward || keys.back || keys.left || keys.right)) travel(flyStep(offset(), keys, seconds, extent));
    if (easing) {
      const t = Math.min(1, (now - easing.start) / ZOOM_DURATION);
      const k = 1 - (1 - t) ** 3;
      camera.position.lerpVectors(easing.from, easing.to, k);
      controls.target.lerpVectors(easing.fromTarget, easing.toTarget, k);
      if (t === 1) easing = null;
      dirty = true;
    }
    const turning = controls.update();
    if (turning) dirty = true;
    hover();
    // Above the threshold the edges hide while the camera moves (a drag, its damping, an ease, a flight)
    const moving = pressed || turning || easing !== null || (flying && (keys.forward || keys.back || keys.left || keys.right));
    const edgesNow = showEdges && !(drawn.edgesOnMove === "hidden" && moving);
    if (lines.visible !== edgesNow) {
      lines.visible = edgesNow;
      dirty = true;
    }
    if (inkDue && now - drewAt >= INK_QUIET_MS) ink();
    if (!dirty) return;
    dirty = false;
    inkDue = true;
    drewAt = now;
    // The fog runs from the near side of the graph to 3 radii past its far side, wherever the camera is
    const sphere = mesh.boundingSphere;
    if (scene.fog && sphere) {
      const d = camera.position.distanceTo(sphere.center);
      fog.near = Math.max(0, d - sphere.radius);
      fog.far = d + 3 * sphere.radius;
    }
    renderer.render(scene, camera);
    placeLabels();
    placeRing();
    placeBadges();
    // What is under a resting pointer may have moved
    hoverDue = true;
  };

  // How far below the stage's middle the fit put the graph's middle, as a share of the stage's height (negative: above)
  let lowered = 0;
  /** Updates the projection, with the frame's middle `lowered` down the stage. */
  function aim(): void {
    const w = stage.clientWidth;
    const h = stage.clientHeight;
    if (lowered !== 0 && w > 0 && h > 0) camera.setViewOffset(w, h, 0, -lowered * h, w, h);
    else camera.clearViewOffset();
  }

  function resize(): void {
    const w = stage.clientWidth;
    const h = stage.clientHeight;
    // A hidden stage has no size: keep the last one
    if (w === 0 || h === 0) return;
    renderer.setSize(w, h);
    camera.aspect = w / h;
    aim();
    dirty = true;
  }
  resize();
  const observer = typeof ResizeObserver === "function" ? new ResizeObserver(resize) : null;
  observer?.observe(stage);

  // A tap (not an orbit drag) picks the node under it, or the nearest within a finger's reach; elsewhere clears
  let down: { x: number; y: number } | null = null;
  const raycaster = new Raycaster();
  /** The node at a canvas point, in pixels: the nearest sphere there, else the nearest centre within `reach`. */
  function pick(x: number, y: number, reach: number): string | null {
    raycaster.setFromCamera(new Vector2((x / canvas.clientWidth) * 2 - 1, -(y / canvas.clientHeight) * 2 + 1), camera);
    const all = projected();
    const visible = all.filter((p) => p.depth > -1 && p.depth < 1);
    const hit = raycaster.intersectObject(mesh).find(({ instanceId }) => visible.includes(all[instanceId!]));
    return hit?.instanceId !== undefined ? nodes[hit.instanceId].id : pickNearest(visible, x, y, reach);
  }
  // The mouse's place over the canvas, for the name of the node a click there would pick; null away from it
  let pointer: { x: number; y: number } | null = null;
  let hoverDue = false;
  /** Names the node under the pointer, at most once a frame; the name stays while the pointer is on it (WCAG 1.4.13). */
  function hover(): void {
    if (!hoverDue) return;
    hoverDue = false;
    const b = hoverBox;
    const p = pointer;
    if (p && b && !down && p.x >= b.left - NAME_REACH && p.x <= b.right + NAME_REACH && p.y >= b.top && p.y <= b.bottom) return;
    const id = p && !down && !locked() ? pick(p.x, p.y, PICK_RADIUS.mouse) : null;
    const next = id === null ? null : index.get(id)!;
    if (next === hovered) return;
    hovered = next;
    dirty = true;
  }
  /** Escape hides a hovered name, until the pointer moves. */
  const onEscape = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || hovered === null) return;
    hovered = null;
    pointer = null;
    dirty = true;
  };
  document.addEventListener("keydown", onEscape);
  const onLeave = () => {
    pointer = null;
    hoverDue = true;
  };
  canvas.addEventListener("pointerleave", onLeave);
  // A press in fly mode with a mouse takes pointer lock and never selects; with the lock held, clicks do nothing
  let lookPress = false;
  const locked = () => document.pointerLockElement === canvas;
  const onDown = (e: PointerEvent) => {
    down = { x: e.clientX, y: e.clientY };
    lookPress = flying && (locked() || (e.pointerType === "mouse" && typeof canvas.requestPointerLock === "function"));
    if (lookPress && !locked()) {
      // Refused (an iframe without allow-pointer-lock, say): dragging looks instead
      Promise.resolve(canvas.requestPointerLock()).catch(() => {});
    }
  };
  const onMove = (e: PointerEvent) => {
    if (e.pointerType !== "touch") {
      const box = canvas.getBoundingClientRect();
      pointer = { x: e.clientX - box.left, y: e.clientY - box.top };
      hoverDue = true;
    }
    if (flying && (locked() || down)) {
      const turned = look(offset(), e.movementX, e.movementY);
      controls.target.copy(camera.position).add(v.fromArray(turned));
      takeCamera();
      dirty = true;
      return;
    }
    // A press that leaves a tap's reach is an orbit drag: it takes the camera from an ease
    if (down && easing && !isTap(down, { x: e.clientX, y: e.clientY })) takeCamera();
  };
  const onWheel = (e: WheelEvent) => {
    if (flying) {
      // OrbitControls is off: the page must not scroll under the view
      e.preventDefault();
      if (e.deltaY !== 0)
        travel(flyStep(offset(), { forward: e.deltaY < 0, back: e.deltaY > 0, left: false, right: false, fast: e.shiftKey }, NOTCH_SECONDS, extent));
      return;
    }
    if (easing) takeCamera();
  };
  const onUp = (e: PointerEvent) => {
    const from = down;
    down = null;
    if (!from || lookPress || !isTap(from, { x: e.clientX, y: e.clientY })) return;
    const box = canvas.getBoundingClientRect();
    onPick(pick(e.clientX - box.left, e.clientY - box.top, e.pointerType === "mouse" ? PICK_RADIUS.mouse : PICK_RADIUS.touch), e);
  };
  canvas.addEventListener("pointerdown", onDown);
  canvas.addEventListener("pointermove", onMove);
  canvas.addEventListener("pointerup", onUp);
  canvas.addEventListener("wheel", onWheel, { passive: false });

  /** The target minus the camera: the view direction, as long as the orbit's radius. */
  function offset(): Point3 {
    return [controls.target.x - camera.position.x, controls.target.y - camera.position.y, controls.target.z - camera.position.z];
  }
  /** Carry the camera and its target by `step`. */
  function travel(step: Point3): void {
    if (step[0] === 0 && step[1] === 0 && step[2] === 0) return;
    v.fromArray(step);
    camera.position.add(v);
    controls.target.add(v);
    takeCamera();
    dirty = true;
  }

  function cameraTo(position: Vector3, target: Vector3, ease: boolean): void {
    if (ease && !reducedMotion) {
      easing = { from: camera.position.clone(), fromTarget: controls.target.clone(), to: position, toTarget: target, start: performance.now() };
    } else {
      easing = null;
      camera.position.copy(position);
      controls.target.copy(target);
    }
    dirty = true;
  }

  const spherical = new Spherical();
  frame = requestAnimationFrame(loop);
  return {
    setPositions(positions) {
      for (const [id, p] of positions) {
        const i = index.get(id);
        if (i !== undefined) pos.set(p, i * 3);
      }
      sizeDue = true;
      place();
    },
    faint(layers) {
      lower = layers;
      // One line per pair of ends, whichever node behind it runs through
      const pairs = new Map<string, [number, number]>();
      const d = layers?.derived ?? [];
      for (let k = 0; k + 2 < d.length; k += 3)
        if (d[k] !== d[k + 1] && d[k] < nodes.length && d[k + 1] < nodes.length) pairs.set(`${d[k]}>${d[k + 1]}`, [d[k], d[k + 1]]);
      derivedIds = [...pairs.values()];
      placeDerived();
      colour();
      dirty = true;
    },
    positions: () => toPositions(nodes, pos),
    paint(painted, palette) {
      (scene.background as Color).set(palette.background);
      inkBackground.value.set(palette.background);
      fog.color.set(palette.background);
      for (const n of painted) {
        const i = index.get(n.id);
        if (i === undefined) continue;
        nodes[i] = n;
        if (labels[i]) labels[i].textContent = n.label;
      }
      widths = [];
      colours = { edge: palette.edge, background: palette.background, highlight: palette.highlight };
      mixes.clear();
      colour();
      earth?.ball.material.color.set(palette.background);
      earth?.grid.material.color.set(mix(palette.edge, palette.background, GRID_INK));
      haloMaterial.color.set(palette.selection);
      labelLayer.style.color = palette.label;
      nameLayer.style.color = palette.label;
      ring.style.borderColor = palette.highlight;
      // Sizes follow the label styles
      place();
    },
    select(id) {
      selected = (id === null ? [] : typeof id === "string" ? [id] : id).flatMap((one) => index.get(one) ?? []);
      labels.forEach((span, i) => span.toggleAttribute("data-selected", selected.includes(i)));
      placeHalo();
      colour();
    },
    light(lit) {
      match = lit && {
        nodes: new Set(lit.nodes.flatMap((id) => index.get(id) ?? [])),
        edges: new Set(lit.edges.flatMap((j) => drawnAt.get(j) ?? [])),
      };
      colour();
    },
    cursor(id) {
      cursor = id === null ? null : (index.get(id) ?? null);
      dirty = true;
    },
    screen() {
      camera.updateMatrixWorld();
      return new Map(projected().flatMap((p) => (p.depth > -1 && p.depth < 1 ? [[p.id, { id: p.id, x: p.x, y: p.y }]] : [])));
    },
    reveal(id, ease) {
      const i = index.get(id);
      if (i === undefined) return;
      camera.updateMatrixWorld();
      const [w, h] = [canvas.clientWidth, canvas.clientHeight];
      const at = projected()[i];
      const by = new Vector3();
      if (at.depth > -1 && at.depth < 1) {
        const to = revealTarget(at, pixelRadius(i) + RING_GAP, w, h, floats?.() ?? []);
        if (!to) return;
        // A pixel at the node's depth, in layout units; the camera goes the other way
        const away = v.set(pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]).sub(camera.position);
        const unitsPerPixel = (2 * Math.tan((FOV * Math.PI) / 360) * away.dot(camera.getWorldDirection(new Vector3()))) / h;
        const [right, up] = [0, 1].map((column) => new Vector3().setFromMatrixColumn(camera.matrixWorld, column));
        by.addScaledVector(right, (at.x - to.x) * unitsPerPixel).addScaledVector(up, (to.y - at.y) * unitsPerPixel);
      } else if (globe) {
        // On the far side: look at it from as far above as now, at once, as an ease would go through the Earth
        const node = new Vector3().fromArray(pos, i * 3);
        const height = camera.position.distanceTo(controls.target);
        userMoved = true;
        return cameraTo(node.clone().sub(v.fromArray(globe.centre)).setLength(height).add(node), node, false);
      } else {
        // Behind the camera, after a zoom or a flight into the graph: look at it
        by.set(pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]).sub(controls.target);
      }
      userMoved = true;
      cameraTo(camera.position.clone().add(by), controls.target.clone().add(by), ease);
    },
    show({ edges, labels: showLabels }) {
      showEdges = edges;
      lines.visible = edges;
      litLines.visible = edges;
      labelLayer.hidden = !showLabels;
      dirty = true;
    },
    fit(ease) {
      if (nodes.length === 0) return;
      sizeDue = true;
      const min = new Vector3(Infinity, Infinity, Infinity);
      const max = new Vector3(-Infinity, -Infinity, -Infinity);
      const points = nodes.map((_, i) => ({ x: pos[i * 3], y: pos[i * 3 + 1], z: pos[i * 3 + 2] }));
      for (const p of points) {
        min.min(v.set(p.x, p.y, p.z));
        max.max(v);
      }
      const centre = min.clone().add(max).multiplyScalar(0.5);
      // The margin leaves the density's scale out, so Fit frames as the first fit did, before the density measured
      const largest = nodes.reduce((r, _, i) => Math.max(r, baseRadiusOf(i)), 0);
      // The graph stays clear of the floats: framed in the band they leave, with its middle in that band's
      const over = clearance?.() ?? { top: 0, feet: [] };
      const band = fitBand(stage.clientWidth, stage.clientHeight, over.top, over.feet);
      const share = band.share;
      lowered = band.lowered;
      const fov = (Math.atan(Math.tan((FOV * Math.PI) / 360) * share) * 360) / Math.PI;
      const distance = Math.max(fitDistance(points, centre, fov, camera.aspect / share) + largest * 2, unit);
      const direction = camera.position.clone().sub(controls.target);
      if (direction.lengthSq() < 1e-12) direction.set(0.35, 0.3, 1);
      direction.normalize();
      camera.near = Math.max(distance / 1000, 1e-4);
      camera.far = distance * 20;
      aim();
      controls.minDistance = unit * 0.2;
      controls.maxDistance = distance * 8;
      cameraTo(centre.clone().add(direction.multiplyScalar(distance)), centre, ease);
    },
    orbit(azimuth, polar) {
      const offset = camera.position.clone().sub(controls.target);
      spherical.setFromVector3(offset);
      spherical.theta += azimuth;
      spherical.phi = Math.min(Math.PI - 0.01, Math.max(0.01, spherical.phi + polar));
      camera.position.copy(controls.target).add(offset.setFromSpherical(spherical));
      camera.lookAt(controls.target);
      takeCamera();
      dirty = true;
    },
    zoom(factor) {
      const offset = camera.position.clone().sub(controls.target);
      const length = Math.min(controls.maxDistance, Math.max(controls.minDistance, offset.length() * factor));
      camera.position.copy(controls.target).add(offset.setLength(length));
      takeCamera();
      dirty = true;
    },
    camera: () => ({ position: camera.position.toArray(), target: controls.target.toArray(), lowered }),
    moved: () => userMoved,
    fly(on) {
      flying = on;
      controls.enabled = !on;
      for (const key of Object.keys(keys) as (keyof FlyKeys)[]) keys[key] = false;
      if (!on && locked()) document.exitPointerLock();
    },
    flyKey(key, isDown) {
      keys[key] = isDown;
    },
    density(next) {
      asked = next;
      sizeDue = true;
      const cue = (next.depthCue ?? "auto") === "auto";
      if ((scene.fog !== null) !== cue) {
        scene.fog = cue ? fog : null;
        // Fog is compiled into each shader: build them again
        for (const m of [nodeMaterial, edgeMaterial, litMaterial, haloMaterial]) m.needsUpdate = true;
      }
      drawn = { ...drawn, depthCue: cue };
      colour();
      ink();
    },
    drawing: () => ({ ...drawn }),
    dispose() {
      cancelAnimationFrame(frame);
      if (locked()) document.exitPointerLock();
      observer?.disconnect();
      canvas.removeEventListener("pointerdown", onDown);
      canvas.removeEventListener("pointermove", onMove);
      canvas.removeEventListener("pointerleave", onLeave);
      document.removeEventListener("keydown", onEscape);
      canvas.removeEventListener("pointerup", onUp);
      canvas.removeEventListener("wheel", onWheel);
      controls.dispose();
      sphere.dispose();
      edgeGeometry.dispose();
      litGeometry.dispose();
      derivedGeometry.dispose();
      derivedMaterial.dispose();
      mesh.dispose();
      for (const part of earth ? [earth.ball, earth.grid] : []) {
        part.geometry.dispose();
        part.material.dispose();
      }
      for (const m of [nodeMaterial, edgeMaterial, litMaterial, haloMaterial]) m.dispose();
      renderer.dispose();
      // Browsers keep only a handful of WebGL contexts: give this one back now, not when it is collected
      renderer.forceContextLoss();
      canvas.remove();
      for (const span of labels) span.remove();
      nameLayer.remove();
    },
  };
}

/** The largest distance of a point from the points' centre. */
function spreadOf(positions: Map<string, Point3>): number {
  const all = [...positions.values()];
  const centre = [0, 1, 2].map((d) => all.reduce((s, p) => s + p[d], 0) / Math.max(all.length, 1));
  return all.reduce((r, p) => Math.max(r, Math.hypot(p[0] - centre[0], p[1] - centre[1], p[2] - centre[2])), 0);
}

/**
 * kosmeo's request for a 3D layout, in the view's units: its link length, and each node's sphere radius. Always
 * 3 dimensions, so a 2D preset that has a 3D form (classic, tree, radial…) lays out in 3D too; one without is refused.
 */
function kosmeoRequest(
  nodes: LayoutNode[],
  edges: [string, string][],
  preset: string,
  capMs: number,
  progress: boolean,
  hide?: Hide3D,
  held?: ReadonlyMap<string, Point3>,
): EngineRequest {
  const unit = autoLinkDistance(nodes.length);
  const index = new Map(nodes.map((node, i) => [node.id, i]));
  // One index space for node and edge types, as the 2D view's
  const types = hide ? [...new Set([...hide.nodeTypes, ...hide.edgeTypes])] : [];
  const typeAt = new Map(types.map((t, i) => [t, i]));
  return {
    ...(hide
      ? {
          hide: hide.choice,
          types,
          nodeType: Uint32Array.from(hide.nodeTypes, (t) => typeAt.get(t)!),
          edgeType: Uint32Array.from(hide.edgeTypes, (t) => typeAt.get(t)!),
        }
      : {}),
    nodeCount: nodes.length,
    edges: Uint32Array.from(edges.flatMap(([s, t]) => [index.get(s)!, index.get(t)!])),
    preset,
    seed: 1,
    size: Float32Array.from(nodes, (node) => unit * SPHERE_RADIUS * ((node.size ?? 8) / 8)),
    captions: null,
    edgeLength: unit,
    frame: null,
    previous: held ? Float32Array.from(nodes.flatMap(({ id }) => held.get(id) ?? [NaN, NaN, NaN])) : null,
    pinned: held ? Uint8Array.from(nodes, ({ id }) => Number(held.has(id))) : null,
    anchor: null,
    capMs,
    progress,
    progressMs: 0,
    options: { dimensions: 3 },
  };
}

/** A hide for kosmeo in 3D: the choice, each node's type (its category) and each edge's, in the order given. */
export interface Hide3D {
  choice: NonNullable<EngineRequest["hide"]>;
  nodeTypes: string[];
  edgeTypes: string[];
}

/** A running layout; stop() ends it and frees its worker. */
export interface Layout3DRun {
  stop(): void;
}

/** The 3D view's layout when none is given, and the one a refused layout falls back to, as in 2D. */
export const DEFAULT_3D_LAYOUT = "classic";

/**
 * Lays the nodes out with kosmeo in its worker (on this thread where the page has none), calling `onPositions` as they
 * move (unless `progress` is false: then once, with the final positions) and with `done` set on the last call, which
 * says how the run went, whether the time limit `capMs` ended it early (LAYOUT_CAP_MS by default; 0 or null: none)
 * and, with `hide`, kosmeo's layers. A `preset` kosmeo refuses is said to `onRefused`, and classic lays the graph out instead; a refused
 * classic is said to `onFailed`, and nothing is laid out.
 */
export function startLayout3d(
  nodes: LayoutNode[],
  edges: [string, string][],
  {
    progress,
    capMs = LAYOUT_CAP_MS,
    preset = DEFAULT_3D_LAYOUT,
    hide,
    places,
    onRefused,
    onFailed,
  }: {
    progress: boolean;
    capMs?: number | null;
    preset?: string;
    hide?: Hide3D;
    /** The located nodes, which stay where they are, and the globe the other nodes stay above. */
    places?: { at: ReadonlyMap<string, Point3>; globe: Globe | null } | null;
    onRefused?(failure: EngineFailure): void;
    onFailed?(failure: EngineFailure): void;
  },
  onPositions: (
    positions: Map<string, Point3>,
    done: boolean,
    end?: { stopped: LayoutStopped | null; layers?: LayerData; ran: ReturnType<typeof ranOf> },
  ) => void,
): Layout3DRun {
  const unit = autoLinkDistance(nodes.length);
  const settle = (positions: Map<string, Point3>) => {
    if (places) for (const [id, at] of positions) positions.set(id, places.at.get(id) ?? (places.globe ? aboveGround(at, places.globe, unit) : at));
    return positions;
  };
  let run: Layout3DRun = startKosmeo3d(
    kosmeoRequest(nodes, edges, preset, capMs || Infinity, progress, hide, places?.at),
    (update) =>
      onPositions(
        settle(toPositions(nodes, update.positions)),
        update.done,
        update.done ? { stopped: update.stopped ?? null, layers: update.layers, ran: ranOf(update, preset) } : undefined,
      ),
    (failure) => {
      if (preset === DEFAULT_3D_LAYOUT) return onFailed?.(failure);
      onRefused?.(failure);
      // The located nodes stay held under classic too
      run = startLayout3d(nodes, edges, { progress, capMs, hide, places, onFailed }, onPositions);
    },
  );
  return { stop: () => run.stop() };
}
