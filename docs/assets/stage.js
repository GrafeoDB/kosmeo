// @ts-check
// The home page's live stage: kosmeo lays a graph out in this page, and the canvas draws its frames. Every position
// drawn comes from kosmeo; the only motion the stage adds is the glide from one result (or frame) to the next.
// Plain ES module, no build step: the site serves kosmeo's package under assets/kosmeo/ and the graphs under
// assets/graphs/ (written by lab/export_graphs.py, the same graphs as the README gallery). 3D is drawn by orbit.js.
import { VIEW, drag, fitAt, turn, zoomBy } from "./orbit.js";

/** @typedef {{ name: string, types: string[], nodeType: number[], labels: string[], edges: number[], root: number | null }} Graph */
/** @typedef {"2D" | "2.5D" | "3D"} Dim */
/** @typedef {"small" | "medium" | "large"} DatasetId */

/**
 * The three datasets, named by size; `nodes` is checked against the file by the stage's test. `hide` holds the node
 * types 2.5D sets behind the rest, picked by Steven from every type's drawing for the most distinctive look.
 */
export const DATASETS = /** @type {const} */ ([
  { id: "small", label: "Small", file: "sample", name: "Pied Piper sample", nodes: 34, hide: ["City"] },
  { id: "medium", label: "Medium", file: "pied-piper", name: "Pied Piper, the full story", nodes: 64, hide: ["City", "Place"] },
  { id: "large", label: "Large", file: "reactome", name: "Human pathways", nodes: 2890, hide: ["Disease"] },
]);
/** The presets offered on every dataset, in their order on the stage. */
export const PRESETS = ["kosmeo", "classic", "multilevel", "radial", "focus", "grouped"];
/** @type {Dim[]} */
export const DIMS = ["2D", "2.5D", "3D"];
/** The 3D forms that have names of their own. */
const FORMS = /** @type {Record<string, string>} */ ({ radial: "onion", focus: "orbit", grouped: "islands" });
/** The name a preset shows in a dimension: `radial` reads `onion` in 3D. */
export const formName = (/** @type {string} */ preset, /** @type {Dim} */ dim) => (dim === "3D" && FORMS[preset]) || preset;
/** Presets whose frames are shown while they run; the others are placed in one step and glide in. */
export const FORCE = new Set(["kosmeo", "classic", "multilevel"]);
/** Combinations too slow for a browser tab, as `dataset/preset/dim`; measured by scripts/stage-timing.ts. */
// kosmeo in 3D takes 43 s on Large and refuses a numeric budget there (0.4.0: bounded energy runs)
export const SLOW = new Set(["large/kosmeo/3D"]);
/** Whether a new seed changes the layout, so "Again" is worth offering; pinned by the stage's test. */
// focus is built, not annealed, in 3D and from 1,000 nodes; classic starts from a fixed layout from 1,000 nodes in 2D,
// but 2.5D's underlay places the hidden nodes from the seed; radial is placed
export const seeded = (/** @type {string} */ preset, /** @type {DatasetId} */ dataset, /** @type {Dim} */ dim) => {
  if (preset === "classic") return dataset !== "large" || dim !== "2D";
  return FORCE.has(preset) || preset === "grouped" || (preset === "focus" && dim !== "3D" && dataset !== "large");
};

/**
 * The node `radial` and `focus` centre on: the graph's root, else the node with the most edges (the lowest index on
 * a tie), so the two agree on a graph without a root.
 * @param {Pick<Graph, "root" | "nodeType" | "edges">} g
 */
export function mainNodeOf(g) {
  if (g.root !== null) return g.root;
  const degree = new Uint32Array(g.nodeType.length);
  for (const v of g.edges) degree[v]++;
  let best = 0;
  for (let i = 1; i < degree.length; i++) if (degree[i] > degree[best]) best = i;
  return best;
}

/**
 * Why a dimension can't be picked now, or null when it can. Greyed options stay on the stage with this as their title.
 * @param {"dataset" | "preset" | "dim"} kind
 * @param {string} id
 * @param {{ dataset: string, preset: string, dim: string }} state
 * @returns {string | null}
 */
export function offReason(kind, id, state) {
  // a dataset or preset can always be picked: the stage falls back to 2D when the dimension doesn't suit it
  if (kind !== "dim") return null;
  const pick = { ...state, dim: id };
  if (SLOW.has(`${pick.dataset}/${pick.preset}/${pick.dim}`)) return "Takes too long in a browser tab; the gallery shows it";
  return null;
}
/**
 * The dimensions a preset offers: 2.5D only where kosmeo takes `hide` (Steven, 2026-12-09: the button is hidden
 * elsewhere, not greyed).
 * @param {string} preset
 * @returns {string[]}
 */
export function dimsFor(preset) {
  return FORCE.has(preset) ? DIMS : DIMS.filter((d) => d !== "2.5D");
}

/**
 * The dimension a pick lands on: the one asked for, or 2D when the preset doesn't offer it or it is greyed.
 * @param {{ dataset: string, preset: string, dim: string }} state
 * @returns {string}
 */
export function dimAfter(state) {
  return dimsFor(state.preset).includes(state.dim) && !offReason("dim", state.dim, state) ? state.dim : "2D";
}
const GLIDE_MS = 500;

/**
 * Fits 2D or 3D positions (x, y used) into a width × height box with `pad` on every side, aspect kept, centred.
 * kosmeo's y points up and the canvas's down, so y is flipped: the largest y is drawn at the top.
 * @param {Float32Array} positions
 * @param {2 | 3} dims
 * @param {number} width
 * @param {number} height
 * @param {number} pad
 * @returns {Float32Array} screen x, y per node
 */
export function fit(positions, dims, width, height, pad) {
  const n = positions.length / dims, out = new Float32Array(n * 2);
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (let i = 0; i < n; i++) {
    const x = positions[i * dims], y = positions[i * dims + 1];
    if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
  }
  const w = width - 2 * pad, h = height - 2 * pad;
  const s = Math.min(w / (x1 - x0 || 1), h / (y1 - y0 || 1));
  const ox = pad + (w - (x1 - x0) * s) / 2, oy = pad + (h - (y1 - y0) * s) / 2;
  for (let i = 0; i < n; i++) {
    out[i * 2] = ox + (positions[i * dims] - x0) * s;
    out[i * 2 + 1] = oy + (y1 - positions[i * dims + 1]) * s;
  }
  return out;
}

/**
 * a + (b - a) × t, element by element, into out.
 * @param {Float32Array} a
 * @param {Float32Array} b
 * @param {number} t
 * @param {Float32Array} out
 */
export function lerp(a, b, t, out) {
  for (let i = 0; i < out.length; i++) out[i] = a[i] + (b[i] - a[i]) * t;
  return out;
}

// kosmeo's full annealing schedule takes 2 to 3 s on the 34-node sample; this budget keeps its 7 crossings in under 1 s
const KOSMEO_BUDGET = 8800;
// grouped plans 161,200 units (4.6 s) in 2.5D on the 64-node Pied Piper; 60,000 draws it in 2.1 s, with fewer crossings
const GROUPED_BUDGET = 60000;
// on the 2,890-node pathways a cap below the start's 216,246 units changes nothing (a million crossings); 400,000 draws it
// with 248 overlaps in 24 s natively, shown in frames as it settles. Making this fast is 0.4.0's speed work.
const KOSMEO_LARGE_BUDGET = 400000;

/**
 * Sets what the stage asks of kosmeo for one run.
 * @param {any} o a kosmeo Options
 * @param {Graph} g
 * @param {string} preset
 * @param {Dim} dim
 * @param {number} seed
 */
export function optionsFor(o, g, preset, dim, seed) {
  o.preset = preset; o.seed = seed; o.measures = true;
  o.types = g.types; o.nodeType = new Uint32Array(g.nodeType);
  if (preset === "radial" || preset === "focus") o.mainNode = mainNodeOf(g);
  if (dim === "3D") o.dimensions = 3;
  // shortcut: the engine hides one node type, so Medium shows City alone; pass every type once 0.4.0 takes several
  if (dim === "2.5D") o.hide = { node: DATASETS.find((d) => d.file === g.name)?.hide[0] };
  // a numeric budget is refused in 3D
  if (preset === "kosmeo" && dim !== "3D") o.budget = g.nodeType.length < 1000 ? KOSMEO_BUDGET : KOSMEO_LARGE_BUDGET;
  if (preset === "grouped" && dim !== "3D" && g.nodeType.length < 1000) o.budget = GROUPED_BUDGET;
  return o;
}

/**
 * Loads kosmeo once: its WebAssembly build, or the plain-JavaScript one where the page refuses WebAssembly. Every
 * caller, also one that comes while the first load is still under way, gets the engine only after its init.
 * @param {string} base the site's assets URL
 * @returns {() => Promise<{ k: any, js: boolean }>}
 */
export function engineLoader(base, importer = (/** @type {string} */ u) => import(u)) {
  /** @type {Promise<{ k: any, js: boolean }> | null} */ let loading = null;
  const load = async (/** @type {string} */ build, /** @type {boolean} */ js) => {
    const k = await importer(`${base}/kosmeo/${build}/index.js`);
    await k.default();
    return { k, js };
  };
  return () => (loading ??= load("asset", false).catch(() => load("js", true)));
}

/** "1 overlap", "149,946 crossings" */
export const count = (/** @type {number} */ n, /** @type {string} */ noun) => `${n.toLocaleString("en-US")} ${noun}${n === 1 ? "" : "s"}`;

/**
 * 2.5D's hidden layer as a plane behind the drawing: each node on it (opacity below 1) shifted by dx, dy; the front
 * stays where it is. A new array; the input as it is without a hidden layer.
 * @param {Float32Array} xy screen x, y per node
 * @param {Float32Array | null} opacity
 * @param {number} dx
 * @param {number} dy
 */
export function behind(xy, opacity, dx, dy) {
  if (!opacity) return xy;
  const out = xy.slice();
  for (let i = 0; i < opacity.length; i++) if (opacity[i] < 1) { out[i * 2] += dx; out[i * 2 + 1] += dy; }
  return out;
}

/** The stat line while a layout runs: how far it is, once the run reports it. */
export const busyLine = (/** @type {number | undefined} */ fraction) =>
  fraction === undefined ? "Laying out…" : `Laying out… ${Math.round(fraction * 100)}%`;

/**
 * The view a wheel turn gives, or null to let the page scroll: the canvas zooms only once the visitor has engaged it
 * (focused by a click or Tab, or with Ctrl held), by how far the wheel turned, and not past its limits.
 * @param {import("./orbit.js").View} v
 * @param {number} deltaY
 * @param {boolean} engaged
 */
export function wheelZoom(v, deltaY, engaged) {
  if (!engaged) return null;
  const next = zoomBy(v, Math.exp(-deltaY * 0.002));
  return next.zoom === v.zoom ? null : next;
}

/** @param {string} c a #rrggbb colour */
const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
/** @param {string} a @param {string} b @param {number} t */
const mix = (a, b, t) => `rgb(${rgb(a).map((v, i) => Math.round(v + (rgb(b)[i] - v) * t)).join(",")})`;
const easeOut = (/** @type {number} */ t) => 1 - (1 - t) ** 3;

/**
 * Builds the stage in `root` and starts the first layout. Returns an unmount that stops the run and the listeners.
 * @param {HTMLElement} root
 * @param {{ base: string }} opts the site's assets URL, without a trailing slash
 * @returns {() => void}
 */
export function mount(root, { base }) {
  const doc = root.ownerDocument, win = /** @type {Window} */ (doc.defaultView);
  const reduced = win.matchMedia("(prefers-reduced-motion: reduce)");
  root.replaceChildren();
  const el = (/** @type {string} */ tag, /** @type {string} */ cls) => Object.assign(doc.createElement(tag), { className: cls });
  const canvas = /** @type {HTMLCanvasElement} */ (el("canvas", "kosmeo-stage__canvas"));
  const dimsHost = el("div", "kosmeo-stage__dims"), stat = el("p", "kosmeo-stage__stat"), live = el("p", "kosmeo-stage__live");
  const dataHost = el("div", "kosmeo-stage__data"), presetHost = el("div", "kosmeo-stage__presets"), bar = el("div", "kosmeo-stage__bar");
  const again = /** @type {HTMLButtonElement} */ (el("button", "kosmeo-stage__again"));
  again.type = "button"; again.textContent = "Again";
  live.setAttribute("aria-live", "polite");
  for (const [host, name] of /** @type {const} */ ([[dimsHost, "Dimensions"], [dataHost, "Dataset"], [presetHost, "Layout"]])) {
    host.setAttribute("role", "group"); host.setAttribute("aria-label", name);
  }
  bar.append(dataHost, presetHost);
  root.append(canvas, dimsHost, stat, live, bar);

  const engine = engineLoader(base);
  /** @type {Record<string, Graph>} */ const cache = {};
  /** @type {DatasetId} */ let dataset = "small";
  /** @type {Dim} */ let dim = "2D";
  let preset = "kosmeo", seed = 1;
  /** @type {import("./orbit.js").View} */ let view = { ...VIEW, zoom: 1 };
  /** @type {Graph | null} */ let graph = null;
  /** @type {Float32Array | null} */ let layoutPos = null; // kosmeo's latest positions (layout space), 2 or 3 per node
  /** @type {Float32Array | null} */ let opacity = null; // per node, below 1 on 2.5D's hidden layer
  /** @type {Uint32Array | null} */ let derived = null; // 2.5D: links through a hidden node, [a, b, via] triples
  /** @type {Float32Array | null} */ let shown = null; // on screen now: x, y (and depth in 3D) per node, CSS px
  /** @type {Float32Array | null} */ let from = null, target = null;
  let t0 = 0, span = 0, raf = 0;
  /** @type {AbortController | null} */ let running = null;
  let colours = readColours();
  let gone = false;

  function readColours() {
    const css = win.getComputedStyle(doc.body);
    const v = (/** @type {string} */ k) => css.getPropertyValue(k).trim();
    const surface = v("--md-default-bg-color--light") || v("--md-default-bg-color");
    const data = [1, 2, 3, 4, 5, 6, 7, 8].map((i) => v(`--sig-data-${i}`));
    return { surface, edge: v("--md-default-fg-color--light"), ring: data, fill: data.map((c) => mix(surface, c, 0.38)) };
  }

  function size() {
    const r = canvas.getBoundingClientRect(), dpr = win.devicePixelRatio || 1;
    canvas.width = Math.round(r.width * dpr); canvas.height = Math.round(r.height * dpr);
    return { w: r.width, h: r.height, dpr };
  }
  let box = size();

  // Drawn as the gallery draws: far edges (an end hidden, or behind the middle in 3D) fainter, nodes far to near,
  // nearer ones brighter and larger in 3D
  function draw() {
    const ctx = canvas.getContext("2d");
    if (!ctx || !graph || !shown) return;
    const n = graph.nodeType.length, big = n > 500, stride = shown.length / n, three = stride === 3;
    const depth = (/** @type {number} */ i) => (three ? /** @type {Float32Array} */ (shown)[i * 3 + 2] : 1);
    const hidden = (/** @type {number} */ i) => opacity !== null && opacity[i] < 1;
    ctx.setTransform(box.dpr, 0, 0, box.dpr, 0, 0);
    ctx.clearRect(0, 0, box.w, box.h);
    ctx.strokeStyle = colours.edge; ctx.lineWidth = 1;
    const alpha = big ? 0.22 : 0.45;
    for (const far of [true, false]) {
      ctx.globalAlpha = far ? alpha / 2.5 : alpha;
      ctx.beginPath();
      for (let e = 0; e < graph.edges.length; e += 2) {
        const a = graph.edges[e], b = graph.edges[e + 1];
        if (far !== (hidden(a) || hidden(b) || Math.min(depth(a), depth(b)) < 0.5)) continue;
        ctx.moveTo(shown[a * stride], shown[a * stride + 1]); ctx.lineTo(shown[b * stride], shown[b * stride + 1]);
      }
      ctx.stroke();
    }
    // 2.5D: the links that run through the plane behind, thin and light between the front nodes they join
    if (derived && derived.length) {
      ctx.globalAlpha = alpha / 2; ctx.lineWidth = 0.5;
      ctx.beginPath();
      for (let k = 0; k + 2 < derived.length; k += 3) {
        const a = derived[k], b = derived[k + 1];
        ctx.moveTo(shown[a * stride], shown[a * stride + 1]); ctx.lineTo(shown[b * stride], shown[b * stride + 1]);
      }
      ctx.stroke();
    }
    const r = n <= 100 ? 5 : big ? 2.4 : 3.2;
    ctx.lineWidth = n <= 100 ? 2 : 1.2;
    const order = Array.from({ length: n }, (_, i) => i);
    // far to near in 3D; in 2.5D the plane behind first, as smaller hollow rings in the edge tone, so the front stands out
    if (three) order.sort((a, b) => depth(a) - depth(b) || a - b);
    else if (opacity) order.sort((a, b) => Number(hidden(b)) - Number(hidden(a)) || a - b);
    for (const i of order) {
      const c = graph.nodeType[i] % 8, d = depth(i), back = hidden(i);
      ctx.globalAlpha = back ? 0.5 : three ? 0.35 + 0.65 * d : 1;
      ctx.beginPath(); ctx.arc(shown[i * stride], shown[i * stride + 1], three ? r * (0.7 + 0.5 * d) : back ? r * 0.75 : r, 0, Math.PI * 2);
      ctx.fillStyle = back ? colours.surface : colours.fill[c]; ctx.fill();
      ctx.strokeStyle = back ? colours.edge : colours.ring[c]; ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }

  /** Moves the drawing toward `next` over `ms`; at once when motion is reduced or nothing is drawn yet. */
  function glide(/** @type {Float32Array} */ next, /** @type {number} */ ms) {
    win.cancelAnimationFrame(raf);
    if (reduced.matches || !shown || shown.length !== next.length || ms <= 0) { shown = next; draw(); return; }
    from = shown.slice(); target = next; t0 = win.performance.now(); span = ms;
    const tick = () => {
      if (!from || !target || !shown) return;
      const t = Math.min(1, (win.performance.now() - t0) / span);
      lerp(from, target, easeOut(t), shown); draw();
      if (t < 1) raf = win.requestAnimationFrame(tick);
    };
    shown = from.slice();
    raf = win.requestAnimationFrame(tick);
  }

  /** @type {ReturnType<typeof fitAt> | null} */ let framed = null; // 3D: the scale fitted when the layout arrived
  // a new layout (or frame) is fitted to the stage at the current turn; turning and zooming keep that scale
  const place = (/** @type {Float32Array} */ pos, refit = true) => {
    if (!graph || pos.length !== graph.nodeType.length * 3) return behind(fit(pos, 2, box.w, box.h, 18), opacity, 6, 8);
    if (refit || !framed) framed = fitAt(pos, view, box.w, box.h, 18);
    return turn(pos, view, framed, box.w, box.h, 18, new Float32Array(pos.length));
  };
  // redraws at once, for a turn or a zoom; also stops a glide toward a target placed for the old view
  const redraw = () => { if (layoutPos) glide(place(layoutPos, false), 0); };

  function say(/** @type {string} */ text, /** @type {boolean} */ busy) {
    stat.textContent = text; root.toggleAttribute("aria-busy", busy);
  }

  async function run() {
    running?.abort();
    const ctl = (running = new AbortController());
    const d = DATASETS.find((x) => x.id === dataset) ?? DATASETS[0];
    const asked = { preset, dim };
    say(busyLine(undefined), true);
    try {
      const { k, js } = await engine();
      const g = (cache[d.file] ??= await (await fetch(`${base}/graphs/${d.file}.json`)).json());
      if (ctl.signal.aborted) return;
      if (graph !== g) { graph = g; shown = null; layoutPos = null; opacity = null; derived = null; }
      const o = optionsFor(new k.Options(), g, asked.preset, asked.dim, seed);
      try {
        // frames also under reduced motion: they carry the progress; only the drawing of them is left out
        const frames = FORCE.has(asked.preset);
        const t = win.performance.now();
        const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, {
          frames, signal: ctl.signal, frameMs: 100,
          onFrame: (/** @type {{ positions: Float32Array, progress?: { fraction: number } }} */ f) => {
            say(busyLine(f.progress?.fraction), true);
            if (reduced.matches) return;
            layoutPos = f.positions; opacity = null; derived = null; glide(place(f.positions), 100);
          },
        });
        const ms = Math.round(win.performance.now() - t);
        try {
          if (ctl.signal.aborted) return;
          layoutPos = Float32Array.from(r.positions);
          opacity = asked.dim === "2.5D" ? Float32Array.from(r.opacity) : null;
          derived = asked.dim === "2.5D" ? Uint32Array.from(r.derived) : null;
          glide(place(layoutPos), frames ? 100 : GLIDE_MS);
          let hid = "";
          if (asked.dim === "2.5D" && r.hidden) hid = `, ${r.hidden.type} hidden`;
          const n = g.nodeType.length.toLocaleString("en-US");
          const line = `${formName(r.drawnAs, asked.dim)}, ${n} nodes: ${count(r.clash, "overlap")}, ${count(r.crossings, "crossing")}${hid}, ${ms} ms${js ? " (JavaScript build)" : ""}`;
          say(line, false);
          live.textContent = `${d.label}, ${d.name}, laid out with ${line}.`;
        } finally { r.free(); }
      } finally { o.free(); }
    } catch (e) {
      if (/** @type {any} */ (e)?.name === "AbortError" || ctl.signal.aborted) return;
      say("kosmeo could not lay this graph out here. The gallery below shows each layout.", false);
    }
  }

  /**
   * One button per option; an option that can't be picked now stays, greyed, with the reason as its title.
   * @param {"dataset" | "preset" | "dim"} kind
   * @param {{ id: string, label: string, sub?: string }[]} items
   * @param {string} on
   * @param {(id: string) => void} pick
   */
  function buttons(kind, items, on, pick) {
    return items.map(({ id, label, sub }) => {
      const b = doc.createElement("button"), why = offReason(kind, id, { dataset, preset, dim });
      b.type = "button"; b.dataset.key = `${kind}:${id}`; b.append(label);
      if (sub) b.append(Object.assign(doc.createElement("span"), { className: "kosmeo-stage__sub", textContent: sub }));
      b.setAttribute("aria-pressed", String(id === on));
      if (why) { b.disabled = true; b.setAttribute("aria-disabled", "true"); b.title = why; }
      b.addEventListener("click", () => pick(id));
      return b;
    });
  }
  /** Applies a choice; a choice that leaves the current dimension unavailable or greyed falls back to 2D. */
  function choose(/** @type {() => void} */ change) {
    change();
    dim = /** @type {Dim} */ (dimAfter({ dataset, preset, dim }));
    if (dim !== "3D") view = { ...VIEW, zoom: 1 };
    render(); run();
  }
  function render() {
    // the buttons are rebuilt; the one that had focus gets it back, so keyboard and screen-reader users keep their place
    const had = root.contains(doc.activeElement) ? /** @type {HTMLElement} */ (doc.activeElement).dataset.key : undefined;
    dataHost.replaceChildren(...buttons("dataset", DATASETS.map((d) => ({ id: d.id, label: d.label, sub: `${d.name} · ${d.nodes.toLocaleString("en-US")} nodes` })), dataset,
      (id) => choose(() => { dataset = /** @type {DatasetId} */ (id); seed = 1; })));
    presetHost.replaceChildren(...buttons("preset", PRESETS.map((p) => ({ id: p, label: formName(p, dim) })), preset,
      (id) => choose(() => { preset = id; seed = 1; })), again);
    dimsHost.replaceChildren(...buttons("dim", dimsFor(preset).map((x) => ({ id: x, label: x })), dim, (id) => choose(() => { dim = /** @type {Dim} */ (id); })));
    again.hidden = !seeded(preset, dataset, dim);
    root.dataset.dim = dim;
    canvas.tabIndex = dim === "3D" ? 0 : -1;
    if (dim === "3D") canvas.setAttribute("aria-label", "3D view: drag or use the arrow keys to turn, + and - to zoom");
    else canvas.removeAttribute("aria-label");
    canvas.setAttribute("aria-hidden", String(dim !== "3D"));
    if (had) /** @type {HTMLElement | null} */ (root.querySelector(`[data-key="${had}"]`))?.focus();
  }
  again.addEventListener("click", () => { seed += 1; run(); });

  // 3D by hand: one pointer turns, two pinch to zoom, the wheel zooms, arrows turn and + and - zoom
  /** @type {Map<number, { x: number, y: number }>} */ const pointers = new Map();
  const apart = () => { const [a, b] = [...pointers.values()]; return Math.hypot(a.x - b.x, a.y - b.y) || 1; };
  canvas.addEventListener("pointerdown", (e) => {
    if (dim !== "3D") return;
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    // keeps a drag on the canvas when the pointer leaves it; a pointer the browser no longer tracks can't be captured
    try { canvas.setPointerCapture(e.pointerId); } catch { /* the drag still works while over the canvas */ }
  });
  canvas.addEventListener("pointermove", (e) => {
    const was = pointers.get(e.pointerId);
    if (!was || dim !== "3D") return;
    if (pointers.size === 1) { view = drag(view, e.clientX - was.x, e.clientY - was.y); pointers.set(e.pointerId, { x: e.clientX, y: e.clientY }); }
    else { const before = apart(); pointers.set(e.pointerId, { x: e.clientX, y: e.clientY }); view = zoomBy(view, apart() / before); }
    redraw();
  });
  const lift = (/** @type {PointerEvent} */ e) => { pointers.delete(e.pointerId); };
  canvas.addEventListener("pointerup", lift);
  canvas.addEventListener("pointercancel", lift);
  canvas.addEventListener("wheel", (e) => {
    const next = dim === "3D" ? wheelZoom(view, e.deltaY, doc.activeElement === canvas || e.ctrlKey) : null;
    if (!next) return; // the page scrolls
    e.preventDefault();
    view = next; redraw();
  }, { passive: false });
  const STEP = (5 * Math.PI) / 180 / 0.01; // 5 degrees, in drag pixels
  canvas.addEventListener("keydown", (e) => {
    if (dim !== "3D") return;
    const turnBy = /** @type {Record<string, [number, number]>} */ ({ ArrowLeft: [-STEP, 0], ArrowRight: [STEP, 0], ArrowUp: [0, -STEP], ArrowDown: [0, STEP] })[e.key];
    if (turnBy) view = drag(view, ...turnBy);
    else if (e.key === "+" || e.key === "=") view = zoomBy(view, 1.1);
    else if (e.key === "-") view = zoomBy(view, 1 / 1.1);
    else return;
    e.preventDefault(); redraw();
  });

  const resized = new win.ResizeObserver(() => { box = size(); if (layoutPos) glide(place(layoutPos), 0); });
  resized.observe(canvas);
  const themed = new win.MutationObserver(() => { colours = readColours(); draw(); });
  themed.observe(doc.body, { attributes: true, attributeFilter: ["data-md-color-scheme"] });

  render();
  run();

  // The pointer, wheel and key listeners sit on the canvas (pointer capture keeps a drag there), so they go with it
  return () => {
    if (gone) return;
    gone = true;
    running?.abort();
    win.cancelAnimationFrame(raf);
    resized.disconnect(); themed.disconnect();
    root.replaceChildren();
  };
}
