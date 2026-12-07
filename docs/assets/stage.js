// @ts-check
// The home page's live stage: kosmeo lays a graph out in this page, and the canvas draws its frames. Every position
// drawn comes from kosmeo; the only motion the stage adds is the glide from one result (or frame) to the next.
// Plain ES module, no build step: the site serves kosmeo's package under assets/kosmeo/ and the graphs under
// assets/graphs/ (written by lab/export_graphs.py, the same graphs as the README gallery).

/** @typedef {"sample" | "clustered-1000" | "folders"} GraphName */
/** @typedef {{ name: string, types: string[], nodeType: number[], labels: string[], edges: number[], root: number | null }} Graph */

/** The presets offered per graph: only the ones that suit it and that kosmeo lays out at its size. */
/** @type {Record<GraphName, string[]>} */
export const OFFER = {
  sample: ["classic", "kosmeo", "stress", "circle", "layered"],
  "clustered-1000": ["multilevel", "classic"],
  folders: ["tree", "radial", "layered"],
};
/** Presets whose frames are shown while they run; the others are placed in one step and glide in. */
export const FORCE = new Set(["kosmeo", "classic", "multilevel", "stress"]);
const GRAPH_NAMES = /** @type {Record<GraphName, string>} */ ({ sample: "Home sample", "clustered-1000": "Clustered, 1,000", folders: "Folder tree" });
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

/**
 * Sets what the stage asks of kosmeo for one run. A tree is fitted to the frame (its subtrees wrapped into rows), as
 * a one-row tree of the folder graph is twelve times wider than tall.
 * @param {any} o a kosmeo Options
 * @param {Graph} g
 * @param {string} preset
 * @param {number} seed
 * @param {{ w: number, h: number }} frame the drawing area in CSS px
 */
export function optionsFor(o, g, preset, seed, frame) {
  o.preset = preset; o.seed = seed; o.measures = true;
  o.types = g.types; o.nodeType = new Uint32Array(g.nodeType);
  if (g.root !== null && ["tree", "radial"].includes(preset)) o.mainNode = g.root;
  if (preset === "tree") { o.frameWidth = frame.w; o.frameHeight = frame.h; o.subtreeRows = "auto"; }
  if (preset === "kosmeo") o.budget = KOSMEO_BUDGET;
  return o;
}

/** The layouts a new seed changes: "Again" is offered on these only. */
export const SEEDED = new Set(FORCE);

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
  const canvas = doc.createElement("canvas");
  canvas.className = "kosmeo-stage__canvas";
  canvas.setAttribute("aria-hidden", "true");
  const stat = doc.createElement("p");
  stat.className = "kosmeo-stage__stat";
  const live = doc.createElement("p");
  live.className = "kosmeo-stage__live";
  live.setAttribute("aria-live", "polite");
  const graphs = doc.createElement("div"), presets = doc.createElement("div");
  graphs.className = presets.className = "kosmeo-stage__pick";
  graphs.setAttribute("role", "group"); graphs.setAttribute("aria-label", "Graph");
  presets.setAttribute("role", "group"); presets.setAttribute("aria-label", "Layout");
  const again = doc.createElement("button");
  again.type = "button"; again.className = "kosmeo-stage__again"; again.textContent = "Again";
  const bar = doc.createElement("div");
  bar.className = "kosmeo-stage__bar";
  bar.append(graphs, presets, again);
  root.append(canvas, stat, live, bar);

  const engine = engineLoader(base);
  let jsBuild = false;
  /** @type {Record<string, Graph>} */ const cache = {};
  /** @type {GraphName} */ let graphName = "sample";
  let preset = OFFER.sample[0], seed = 1;
  /** @type {Graph | null} */ let graph = null;
  /** @type {Float32Array | null} */ let layoutPos = null; // kosmeo's latest positions (layout space)
  let dims = /** @type {2 | 3} */ (2);
  /** @type {Float32Array | null} */ let shown = null; // what is on screen now (CSS px)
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

  function draw() {
    const ctx = canvas.getContext("2d");
    if (!ctx || !graph || !shown) return;
    const n = graph.nodeType.length, big = n > 500;
    ctx.setTransform(box.dpr, 0, 0, box.dpr, 0, 0);
    ctx.clearRect(0, 0, box.w, box.h);
    ctx.globalAlpha = big ? 0.22 : 0.45;
    ctx.strokeStyle = colours.edge; ctx.lineWidth = 1;
    ctx.beginPath();
    for (let e = 0; e < graph.edges.length; e += 2) {
      const a = graph.edges[e] * 2, b = graph.edges[e + 1] * 2;
      ctx.moveTo(shown[a], shown[a + 1]); ctx.lineTo(shown[b], shown[b + 1]);
    }
    ctx.stroke();
    ctx.globalAlpha = 1;
    const r = n <= 100 ? 5 : big ? 2.4 : 3.2;
    ctx.lineWidth = n <= 100 ? 2 : 1.2;
    for (let i = 0; i < n; i++) {
      const c = graph.nodeType[i] % 8;
      ctx.beginPath(); ctx.arc(shown[i * 2], shown[i * 2 + 1], r, 0, Math.PI * 2);
      ctx.fillStyle = colours.fill[c]; ctx.fill();
      ctx.strokeStyle = colours.ring[c]; ctx.stroke();
    }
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

  const place = (/** @type {Float32Array} */ pos) => fit(pos, dims, box.w, box.h, 18);

  function say(/** @type {string} */ text, /** @type {boolean} */ busy) {
    stat.textContent = text; root.toggleAttribute("aria-busy", busy);
  }

  let first = true; // the first layout is placed without frames: the hero's mark is the page's one moving element then
  async function run() {
    running?.abort();
    const ctl = (running = new AbortController());
    say("Laying out…", true);
    try {
      const { k, js } = await engine();
      jsBuild = js;
      const g = (cache[graphName] ??= await (await fetch(`${base}/graphs/${graphName}.json`)).json());
      if (ctl.signal.aborted) return;
      if (graph !== g) { graph = g; shown = null; layoutPos = null; }
      const o = new k.Options();
      try {
        optionsFor(o, g, preset, seed, { w: box.w - 36, h: box.h - 36 });
        const frames = FORCE.has(preset) && !reduced.matches && !first;
        first = false;
        const t = win.performance.now();
        const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, {
          frames, signal: ctl.signal, frameMs: 100,
          onFrame: (/** @type {{ positions: Float32Array }} */ f) => { layoutPos = f.positions; glide(place(f.positions), 100); },
        });
        const ms = Math.round(win.performance.now() - t);
        try {
          if (ctl.signal.aborted) return;
          layoutPos = Float32Array.from(r.positions);
          glide(place(layoutPos), frames ? 100 : GLIDE_MS);
          const n = g.nodeType.length.toLocaleString("en-US");
          const line = `${r.drawnAs}, ${n} nodes: ${count(r.clash, "overlap")}, ${count(r.crossings, "crossing")}, ${ms} ms${jsBuild ? " (JavaScript build)" : ""}`;
          say(line, false);
          live.textContent = `${GRAPH_NAMES[graphName]} laid out with ${line}.`;
        } finally { r.free(); }
      } finally { o.free(); }
    } catch (e) {
      if (/** @type {any} */ (e)?.name === "AbortError" || ctl.signal.aborted) return;
      say("kosmeo could not lay this graph out here. The gallery below shows each layout.", false);
    }
  }

  function buttons(/** @type {HTMLElement} */ host, /** @type {string[]} */ ids, /** @type {(id: string) => string} */ label, /** @type {string} */ on, /** @type {(id: string) => void} */ pick) {
    host.replaceChildren(...ids.map((id) => {
      const b = doc.createElement("button");
      b.type = "button"; b.textContent = label(id); b.setAttribute("aria-pressed", String(id === on));
      b.addEventListener("click", () => pick(id));
      return b;
    }));
  }
  function pickers() {
    buttons(graphs, Object.keys(OFFER), (id) => GRAPH_NAMES[/** @type {GraphName} */ (id)], graphName, (id) => {
      graphName = /** @type {GraphName} */ (id); preset = OFFER[graphName][0]; seed = 1; pickers(); run();
    });
    buttons(presets, OFFER[graphName], (id) => id, preset, (id) => { preset = id; pickers(); run(); });
    again.hidden = !SEEDED.has(preset);
  }
  again.addEventListener("click", () => { seed += 1; run(); });

  // glide(…, 0) also stops a glide under way, which would otherwise keep easing toward a target fitted to the old box
  const resized = new win.ResizeObserver(() => { box = size(); if (layoutPos) glide(place(layoutPos), 0); });
  resized.observe(canvas);
  const themed = new win.MutationObserver(() => { colours = readColours(); draw(); });
  themed.observe(doc.body, { attributes: true, attributeFilter: ["data-md-color-scheme"] });

  pickers();
  run();

  return () => {
    if (gone) return;
    gone = true;
    running?.abort();
    win.cancelAnimationFrame(raf);
    resized.disconnect(); themed.disconnect();
    root.replaceChildren();
  };
}
