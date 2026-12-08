// @ts-check
// The gallery page: filters by 2D, 2.5D and 3D, and a card per tile (the larger image, the dataset, its size and the
// options that drew it). Plain ES module, no build step; every tile is a link to its own anchor, so the page works
// without it. Zensical's instant navigation swaps pages without reloading: each new page unmounts the previous one.

const DIMS = ["All", "2D", "2.5D", "3D"];

/** @param {HTMLElement} grid */
export function mount(grid) {
  const doc = grid.ownerDocument;
  const tiles = /** @type {HTMLAnchorElement[]} */ ([...grid.querySelectorAll("a.kosmeo-tile")]);

  const bar = doc.createElement("div");
  bar.className = "kosmeo-filter";
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", "Show");
  const count = doc.createElement("span");
  count.className = "kosmeo-filter__count";
  count.setAttribute("aria-live", "polite");
  const buttons = DIMS.map((d) => {
    const b = doc.createElement("button");
    b.type = "button"; b.textContent = d; b.setAttribute("aria-pressed", String(d === "All"));
    b.addEventListener("click", () => show(d));
    return b;
  });
  bar.append(...buttons, count);
  grid.before(bar);

  function show(/** @type {string} */ dim) {
    for (const b of buttons) b.setAttribute("aria-pressed", String(b.textContent === dim));
    for (const t of tiles) t.hidden = dim !== "All" && t.dataset.dim !== dim;
    const n = tiles.filter((t) => !t.hidden).length;
    count.textContent = `${n} ${n === 1 ? "tile" : "tiles"}`;
  }
  show("All");

  const dialog = doc.createElement("dialog");
  dialog.className = "kosmeo-card";
  dialog.setAttribute("aria-labelledby", "kosmeo-card-title");
  // Focus sits on the card itself, so the arrow keys work however it opened (a click, a link, a step)
  dialog.tabIndex = -1;
  dialog.innerHTML = `<div class="kosmeo-card__image"></div>
<div class="kosmeo-card__text">
  <h2 id="kosmeo-card-title"></h2>
  <p class="kosmeo-card__what"></p>
  <p class="kosmeo-card__size"></p>
  <p class="kosmeo-card__label">Options</p>
  <pre><code class="kosmeo-card__call"></code></pre>
  <p class="kosmeo-card__licence"><span></span> <a>Sources and credits</a></p>
  <div class="kosmeo-card__nav">
    <button type="button" data-step="-1" aria-label="Previous tile">←</button>
    <button type="button" data-step="1" aria-label="Next tile">→</button>
    <button type="button" data-close>Close</button>
  </div>
</div>`;
  doc.body.append(dialog);
  /** @type {HTMLAnchorElement} */ (dialog.querySelector(".kosmeo-card__licence a")).href = new URL("../credits/", doc.baseURI).href;
  const $ = (/** @type {string} */ s) => /** @type {HTMLElement} */ (dialog.querySelector(s));
  /** @type {HTMLAnchorElement | null} */ let current = null;

  function open(/** @type {HTMLAnchorElement} */ t) {
    current = t;
    const d = t.dataset;
    $(".kosmeo-card__image").replaceChildren(...[...t.querySelectorAll("img")].map((i) => {
      const c = /** @type {HTMLImageElement} */ (i.cloneNode()); c.loading = "eager"; return c;
    }));
    $("h2").textContent = d.caption ?? "";
    $(".kosmeo-card__what").textContent = d.what ?? "";
    $(".kosmeo-card__size").textContent = d.size ?? "";
    $(".kosmeo-card__call").textContent = d.call ?? "";
    $(".kosmeo-card__licence span").textContent = `Licence: ${d.licence}.`;
    history.replaceState(null, "", `#${t.id}`);
    if (!dialog.open) {
      dialog.showModal();
      dialog.focus();
    }
  }
  function step(/** @type {number} */ by) {
    const seen = tiles.filter((t) => !t.hidden);
    if (!current || !seen.length) return;
    open(seen[(seen.indexOf(current) + by + seen.length) % seen.length]);
  }

  grid.addEventListener("click", (e) => {
    const t = /** @type {HTMLElement} */ (e.target).closest("a.kosmeo-tile");
    if (!t || /** @type {MouseEvent} */ (e).ctrlKey || /** @type {MouseEvent} */ (e).metaKey) return;
    e.preventDefault();
    open(/** @type {HTMLAnchorElement} */ (t));
  });
  dialog.addEventListener("click", (e) => {
    const el = /** @type {HTMLElement} */ (e.target);
    if (el === dialog || el.closest("[data-close]")) dialog.close();
    const s = el.closest("[data-step]");
    if (s) step(Number(/** @type {HTMLElement} */ (s).dataset.step));
  });
  // The theme moves focus to a hash's target after a tile link (here behind the modal card, so to nothing): take it back
  dialog.addEventListener("focusout", (e) => {
    if (!e.relatedTarget) setTimeout(() => dialog.open && !dialog.contains(doc.activeElement) && dialog.focus());
  });
  dialog.addEventListener("keydown", (e) => {
    if (e.key === "ArrowLeft") step(-1);
    if (e.key === "ArrowRight") step(1);
  });
  dialog.addEventListener("close", () => {
    history.replaceState(null, "", location.pathname + location.search);
    current?.focus();
  });

  const fromHash = () => {
    const linked = tiles.find((t) => `#${t.id}` === location.hash);
    if (linked) open(linked);
  };
  fromHash();
  // A link to another tile on this same page changes only the hash
  addEventListener("hashchange", fromHash);

  return () => {
    removeEventListener("hashchange", fromHash);
    dialog.remove();
  };
}

let unmount = /** @type {(() => void) | null} */ (null);
function start() {
  unmount?.();
  unmount = null;
  const grid = /** @type {HTMLElement | null} */ (document.querySelector("[data-gallery]"));
  if (grid) unmount = mount(grid);
}
const w = /** @type {any} */ (window);
if (w.document$) w.document$.subscribe(start);
else start();
