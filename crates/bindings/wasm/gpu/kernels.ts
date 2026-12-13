// `classic`'s iteration on integers in WGSL: the same bytes as `FixedClassic` (crates/kosmeo-multilevel) over the tree of
// kosmeo-fixed. Every sum is exact, so the order the GPU adds in never shows. 64-bit values are two words, the low one
// first (vec2<u32>), 128-bit ones four (U). What a kernel can't hold raises a flag in ERR; the driver then gives the
// level up and the CPU runs it. Once ERR or DONE is set every later kernel does nothing.

/** Invocations per workgroup of the kernels that run once per node or cell. */
export const GROUP = 256;
/** How deep a tree gets on the GPU; a deeper one stays on the CPU. */
export const DEPTH = 16;
/** The places in `g` (32-bit words) the driver reads or sets. */
export const AT = { lowX: 0, lowY: 1, error: 7, speed: 20, efficiency: 22, iterations: 80, spent: 82, settled: 84, done: 85 };
/** The length of `g`. */
export const GLOBALS = 96;

const HEAD = /* wgsl */ `
struct P { n: u32, depth: u32, cells: u32, edges: u32, optimal: u32, optimalRoot: u32, theta2: u32, cap: u32, tolerance: u32, unit: u32, allowance: vec2<u32> };
@group(0) @binding(0) var<uniform> prm: P;
const LOX = 0u; const LOY = 1u; const HIX = 2u; const HIY = 3u; const K = 4u; const ROOTX = 5u; const ROOTY = 6u; const ERR = 7u;
const SWING = 8u; const TRACT = 10u; const MOVED = 12u; const LENGTH = 16u; const PAIRS = 18u; const SPEED = 20u; const EFF = 22u;
const CURSOR = 32u; const UP = 33u; const OVER = 34u; const FAR = 36u; const COUNT = 40u;
const ITER = 80u; const SPENT = 82u; const SETTLED = 84u; const DONE = 85u;
const NONE = 0xffffffffu; const LEAF = 8u; const ONE = 65536u; const PMAX = 268435456;
const SPOT = 1u; const DEEP = 2u; const FULL = 4u; const LOST = 16u; const WIDE = 64u; const SUM = 512u;
fn bits(x: u32) -> u32 { return 32u - countLeadingZeros(x); }
fn bits64(x: vec2<u32>) -> u32 { return select(bits(x.x), 32u + bits(x.y), x.y != 0u); }
fn add(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> { let lo = a.x + b.x; return vec2<u32>(lo, a.y + b.y + select(0u, 1u, lo < a.x)); }
fn neg(a: vec2<u32>) -> vec2<u32> { let lo = ~a.x + 1u; return vec2<u32>(lo, ~a.y + select(0u, 1u, lo == 0u)); }
fn sub(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> { return vec2<u32>(a.x - b.x, a.y - b.y - select(0u, 1u, a.x < b.x)); }
fn less(a: vec2<u32>, b: vec2<u32>) -> bool { return a.y < b.y || (a.y == b.y && a.x < b.x); }
fn minus(a: vec2<u32>) -> bool { return a.y >= 0x80000000u; }
fn abs64(a: vec2<u32>) -> vec2<u32> { if (minus(a)) { return neg(a); } return a; }
fn ext(v: i32) -> vec2<u32> { return vec2<u32>(bitcast<u32>(v), bitcast<u32>(v >> 31u)); }
fn mul(a: u32, b: u32) -> vec2<u32> {
  let al = a & 0xffffu; let ah = a >> 16u; let bl = b & 0xffffu; let bh = b >> 16u;
  let ll = al * bl; let lh = al * bh; let hl = ah * bl; let mid = lh + hl; let lo = ll + (mid << 16u);
  return vec2<u32>(lo, ah * bh + (mid >> 16u) + select(0u, 0x10000u, mid < lh) + select(0u, 1u, lo < ll));
}
// The low 64 bits of a 64 by 32-bit product
fn mul32(a: vec2<u32>, b: u32) -> vec2<u32> { let p = mul(a.x, b); return vec2<u32>(p.x, p.y + a.y * b); }
fn shr(a: vec2<u32>, s: u32) -> vec2<u32> {
  if (s == 0u) { return a; } if (s >= 64u) { return vec2<u32>(0u); } if (s >= 32u) { return vec2<u32>(a.y >> (s - 32u), 0u); }
  return vec2<u32>((a.x >> s) | (a.y << (32u - s)), a.y >> s);
}
// Arithmetic, 0 < s < 32
fn sar(a: vec2<u32>, s: u32) -> vec2<u32> { return vec2<u32>((a.x >> s) | (a.y << (32u - s)), bitcast<u32>(bitcast<i32>(a.y) >> s)); }
fn shl(a: vec2<u32>, s: u32) -> vec2<u32> {
  if (s == 0u) { return a; } if (s >= 64u) { return vec2<u32>(0u); } if (s >= 32u) { return vec2<u32>(0u, a.x << (s - 32u)); }
  return vec2<u32>(a.x << s, (a.y << s) | (a.x >> (32u - s)));
}
// floor(n / d), bit by bit from where d's leading bit meets n's
fn div(n0: vec2<u32>, d: vec2<u32>) -> vec2<u32> {
  if (n0.y == 0u && d.y == 0u) { return vec2<u32>(n0.x / d.x, 0u); }
  let bn = bits64(n0); let bd = bits64(d);
  if (bn < bd) { return vec2<u32>(0u); }
  var n = n0; var q = vec2<u32>(0u); var t = shl(d, bn - bd);
  for (var i = i32(bn - bd); i >= 0; i--) {
    if (!less(n, t)) { n = sub(n, t); if (i >= 32) { q.y |= 1u << u32(i - 32); } else { q.x |= 1u << u32(i); } }
    t = vec2<u32>((t.x >> 1u) | (t.y << 31u), t.y >> 1u);
  }
  return q;
}
// floor(sqrt(x)): an f32 guess, one exact Newton step, then an exact fix-up
fn isqrt(x: vec2<u32>) -> u32 {
  let fx = f32(x.y) * 4294967296.0 + f32(x.x);
  var r = u32(min(sqrt(fx), 4294967040.0));
  if (x.y != 0u) {
    let sq = mul(r, r);
    if (less(x, sq)) { let e = sub(sq, x); r -= u32((f32(e.y) * 4294967296.0 + f32(e.x)) / (2.0 * f32(r))); }
    else { let e = sub(x, sq); let by = u32((f32(e.y) * 4294967296.0 + f32(e.x)) / (2.0 * f32(r))); r = select(r + by, NONE, r > NONE - by); }
  }
  for (var i = 0u; i < 4u && less(x, mul(r, r)); i++) { r -= 1u; }
  for (var i = 0u; i < 4u && r != NONE && !less(x, mul(r + 1u, r + 1u)); i++) { r += 1u; }
  return r;
}
fn norm(x: vec2<u32>, y: vec2<u32>) -> vec2<u32> {
  var a = abs64(x); var b = abs64(y); var s = 0u;
  if ((a.y | b.y) != 0u || ((a.x | b.x) >> 31u) != 0u) { s = max(bits64(a), bits64(b)) - 31u; a = shr(a, s); b = shr(b, s); }
  return shl(vec2<u32>(isqrt(add(mul(a.x, a.x), mul(b.x, b.x))), 0u), s);
}
`;

// 128-bit arithmetic, for the kernels that need it
const WIDE = /* wgsl */ `
alias U = vec4<u32>;
fn u(a: vec2<u32>) -> U { return U(a, 0u, 0u); }
fn mul64(a: vec2<u32>, b: vec2<u32>) -> U {
  let ll = mul(a.x, b.x); let lh = mul(a.x, b.y); let hl = mul(a.y, b.x); let hh = mul(a.y, b.y);
  let m1 = ll.y + lh.x; let c1 = select(0u, 1u, m1 < lh.x); let m2 = m1 + hl.x; let c2 = select(0u, 1u, m2 < hl.x);
  let t1 = lh.y + hl.y; let d1 = select(0u, 1u, t1 < lh.y); let t2 = t1 + hh.x; let d2 = select(0u, 1u, t2 < hh.x); let t3 = t2 + c1 + c2; let d3 = select(0u, 1u, t3 < t2);
  return U(ll.x, m2, t3, hh.y + d1 + d2 + d3);
}
fn lessU(a: U, b: U) -> bool { for (var i = 3; i >= 0; i--) { if (a[i] != b[i]) { return a[i] < b[i]; } } return false; }
fn addU(a: U, b: U) -> U { var r: U; var c = 0u; for (var i = 0; i < 4; i++) { let t = a[i] + b[i]; let v = t + c; c = select(0u, 1u, t < b[i] || v < t); r[i] = v; } return r; }
fn subU(a: U, b: U) -> U { var r: U; var c = 0u; for (var i = 0; i < 4; i++) { let t = a[i] - b[i]; let v = t - c; c = select(0u, 1u, a[i] < b[i] || t < c); r[i] = v; } return r; }
fn shlU(a: U, s: u32) -> U { var r: U; let w = i32(s / 32u); let b = s % 32u; for (var i = 3; i >= 0; i--) { var v = 0u; if (i >= w) { v = a[i - w] << b; if (b > 0u && i > w) { v |= a[i - w - 1] >> (32u - b); } } r[i] = v; } return r; }
fn shrU(a: U, s: u32) -> U { var r: U; let w = i32(s / 32u); let b = s % 32u; for (var i = 0; i < 4; i++) { var v = 0u; if (i + w < 4) { v = a[i + w] >> b; if (b > 0u && i + w < 3) { v |= a[i + w + 1] << (32u - b); } } r[i] = v; } return r; }
fn bitsU(a: U) -> u32 { for (var i = 3; i >= 0; i--) { if (a[i] != 0u) { return 32u * u32(i) + bits(a[i]); } } return 0u; }
fn divU(n0: U, d: U) -> U {
  let bn = bitsU(n0); let bd = bitsU(d); var q = U(0u); if (bn < bd) { return q; }
  var n = n0;
  for (var i = i32(bn - bd); i >= 0; i--) { let t = shlU(d, u32(i)); if (!lessU(n, t)) { n = subU(n, t); q[i / 32] |= 1u << (u32(i) % 32u); } }
  return q;
}
fn mulU(a: U, b: vec2<u32>) -> U {
  if (bitsU(a) + bits64(b) > 127u) { fail(WIDE); }
  let lo = mul64(a.xy, b); let hi = mul64(a.zw, b); return U(lo.xy, add(lo.zw, hi.xy));
}
// Saturated to 64 bits
fn narrow(a: U) -> vec2<u32> { return select(a.xy, vec2<u32>(NONE), (a.z | a.w) != 0u); }
`;

const G = (binding: number) => /* wgsl */ `@group(0) @binding(${binding}) var<storage, read_write> g: array<atomic<u32>>;
fn fail(code: u32) { atomicOr(&g[ERR], code); }
fn load2(at: u32) -> vec2<u32> { return vec2<u32>(atomicLoad(&g[at]), atomicLoad(&g[at + 1u])); }
// How many nodes this dispatch is over: none once the level ended or failed
fn nodes() -> u32 { return select(prm.n, 0u, (atomicLoad(&g[DONE]) | atomicLoad(&g[ERR])) != 0u); }
// A node's place in the root cell, 31 bits of a fraction of its side per axis: bit 30 - d is its quarter at depth d
fn keyOf(at: vec2<i32>) -> vec2<u32> {
  let o = (bitcast<vec2<u32>>(at) - vec2<u32>(atomicLoad(&g[ROOTX]), atomicLoad(&g[ROOTY]))) << vec2<u32>(atomicLoad(&g[UP]));
  let by = atomicLoad(&g[OVER]); return vec2<u32>(mul(o.x, by).y, mul(o.y, by).y);
}
`;

// Exact 64-bit sums: first over a workgroup, then that into `g`. A sum past 64 bits fails the level
const SUMS = /* wgsl */ `
var<workgroup> acc: array<atomic<u32>, 4>;
fn high(old: u32, by: u32, carry: u32) { if (by > NONE - carry || old > NONE - (by + carry)) { fail(SUM); } }
fn add_w(at: u32, v: vec2<u32>) { let old = atomicAdd(&acc[at], v.x); let c = select(0u, 1u, old + v.x < old); if ((v.y | c) != 0u) { high(atomicAdd(&acc[at + 1u], v.y + c), v.y, c); } }
fn out(at: u32, to: u32) {
  let v = vec2<u32>(atomicLoad(&acc[at]), atomicLoad(&acc[at + 1u]));
  let old = atomicAdd(&g[to], v.x); let c = select(0u, 1u, old + v.x < old); if ((v.y | c) != 0u) { high(atomicAdd(&g[to + 1u], v.y + c), v.y, c); }
}
`;

// A cell while the tree is built (top down), what it holds (bottom up), and as the walk reads it
const CELL = /* wgsl */ `
struct C { path: vec2<u32>, count: u32, depth: u32, first: u32, kids: u32, rope: u32, start: u32 };
struct H { moment: vec4<u32>, low: vec2<i32>, high: vec2<i32>, mass: u32, x: u32, y: u32, z: u32 };
struct W { centre: vec2<i32>, farFrom: vec2<u32>, path: vec2<u32>, mass: u32, rope: u32, first: u32, count: u32, shift: u32, z: u32 };
struct B { at: vec2<i32>, mass: u32, index: u32 };
`;

const LEVEL = (binding: number) => /* wgsl */ `
struct L { d: u32, a: u32, b: u32, c: u32 }; @group(0) @binding(${binding}) var<uniform> lv: L;
fn levelStart(d: u32) -> u32 { var s = 0u; for (var i = 0u; i < d; i++) { s += atomicLoad(&g[COUNT + i]); } return s; }
`;

/** Each kernel's WGSL, its entry point `main`, its variables named as the driver's buffers. */
export const KERNELS: Record<string, string> = {
  // The bounding box, biased to unsigned so one atomic type serves
  bbox: HEAD + G(1) + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<vec2<i32>>;
var<workgroup> box: array<atomic<u32>, 4>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  if (t == 0u) { atomicStore(&box[0], NONE); atomicStore(&box[1], NONE); }
  workgroupBarrier();
  if (id.x < nodes()) {
    let p = bitcast<vec2<u32>>(pos[id.x]) ^ vec2<u32>(0x80000000u);
    atomicMin(&box[0], p.x); atomicMin(&box[1], p.y); atomicMax(&box[2], p.x); atomicMax(&box[3], p.y);
  }
  workgroupBarrier();
  if (t == 0u) { atomicMin(&g[LOX], atomicLoad(&box[0])); atomicMin(&g[LOY], atomicLoad(&box[1])); atomicMax(&g[HIX], atomicLoad(&box[2])); atomicMax(&g[HIY], atomicLoad(&box[3])); }
}`,

  // The root cell; resets the box, the cell counts and the bodies' cursor
  root: HEAD + CELL + G(1) + /* wgsl */ `
@group(0) @binding(2) var<storage, read_write> cells: array<C>;
@compute @workgroup_size(1) fn main() {
  if (nodes() == 0u) { return; }
  let x0 = atomicLoad(&g[LOX]); let y0 = atomicLoad(&g[LOY]); let x1 = atomicLoad(&g[HIX]); let y1 = atomicLoad(&g[HIY]);
  let k = bits(max(x1 - x0, y1 - y0)); let low = vec2<u32>(x0, y0) ^ vec2<u32>(0x80000000u);
  atomicStore(&g[K], k); atomicStore(&g[ROOTX], low.x); atomicStore(&g[ROOTY], low.y);
  atomicStore(&g[LOX], NONE); atomicStore(&g[LOY], NONE); atomicStore(&g[HIX], 0u); atomicStore(&g[HIY], 0u);
  atomicStore(&g[COUNT], 1u); for (var i = 1u; i < ITER - COUNT; i++) { atomicStore(&g[COUNT + i], 0u); }
  atomicStore(&g[CURSOR], 0u);
  if (prm.n <= LEAF || k == 0u) { fail(SPOT); return; }
  let side = max(x1 - x0, y1 - y0) + 1u; let up = countLeadingZeros(side);
  atomicStore(&g[UP], up); atomicStore(&g[OVER], div(vec2<u32>(NONE, 0x7fffffffu), vec2<u32>(side << up, 0u)).x);
  // side^2 2^16 / theta^2 in two steps of 64 bits
  let s2 = mul(side, side); let t = vec2<u32>(prm.theta2, 0u); let q = div(s2, t);
  var far = add(shl(q, 16u), div(shl(sub(s2, mul32(q, prm.theta2)), 16u), t)); if (q.y >= 0x10000u) { far = vec2<u32>(NONE); }
  atomicStore(&g[FAR], far.x); atomicStore(&g[FAR + 1u], far.y);
  cells[0] = C(vec2<u32>(0u), prm.n, 0u, 0u, 0u, NONE, NONE);
}`,

  // Each node moves to its cell of depth d: into the leaf's bodies, or its quarter is counted
  split: HEAD + CELL + G(2) + LEVEL(1) + /* wgsl */ `
@group(0) @binding(3) var<storage, read> pos: array<vec2<i32>>;
@group(0) @binding(4) var<storage, read> cells: array<C>;
@group(0) @binding(5) var<storage, read_write> slot: array<u32>;
@group(0) @binding(6) var<storage, read_write> cnt: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read> kid: array<u32>;
@group(0) @binding(8) var<storage, read> node: array<vec4<u32>>;
@group(0) @binding(9) var<storage, read_write> bodies: array<B>;
@group(0) @binding(10) var<storage, read_write> bodyLeaf: array<u32>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x; if (i >= nodes()) { return; }
  var c = 0u;
  if (lv.d > 0u) { let s = slot[i]; if (s == NONE) { return; } c = kid[s]; }
  let cell = cells[c];
  if (cell.start != NONE) {
    let at = cell.start + atomicAdd(&cnt[4u * c], 1u);
    bodies[at] = B(pos[i], node[i].x, i); bodyLeaf[at] = c; slot[i] = NONE; return;
  }
  if (lv.d == prm.depth) { fail(DEEP); slot[i] = NONE; return; }
  let q = (keyOf(pos[i]) >> vec2<u32>(30u - lv.d)) & vec2<u32>(1u);
  let s = 4u * c + 2u * q.x + q.y;
  atomicAdd(&cnt[s], 1u); slot[i] = s;
}`,

  // The children of depth d's cells
  alloc: HEAD + CELL + G(2) + LEVEL(1) + /* wgsl */ `
@group(0) @binding(3) var<storage, read_write> cells: array<C>;
@group(0) @binding(4) var<storage, read_write> cnt: array<u32>;
@group(0) @binding(5) var<storage, read_write> kid: array<u32>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u) {
  let count = atomicLoad(&g[COUNT + lv.d]); if (id.x >= count || nodes() == 0u) { return; }
  let base = levelStart(lv.d); let c = base + id.x; let cell = cells[c];
  if (cell.start != NONE) { return; }
  var n: array<u32, 4>; var m = 0u;
  for (var q = 0u; q < 4u; q++) { n[q] = cnt[4u * c + q]; cnt[4u * c + q] = 0u; m += select(0u, 1u, n[q] > 0u); }
  let first = base + count + atomicAdd(&g[COUNT + lv.d + 1u], m);
  if (first + m > prm.cells) { fail(FULL); return; }
  cells[c].first = first; cells[c].kids = m;
  let k = atomicLoad(&g[K]) - lv.d - 1u; var at = first;
  for (var q = 0u; q < 4u; q++) {
    if (n[q] == 0u) { continue; }
    var start = NONE;
    if (n[q] <= LEAF || k == 0u) { start = atomicAdd(&g[CURSOR], n[q]); }
    kid[4u * c + q] = at;
    cells[at] = C(2u * cell.path + vec2<u32>(q >> 1u, q & 1u), n[q], lv.d + 1u, 0u, 0u,
      select(at + 1u, cell.rope, at + 1u == first + m), start);
    at++;
  }
}`,

  // What depth d's cells hold, from their bodies or their children, and their form for the walk
  up: HEAD + CELL + G(2) + LEVEL(1) + /* wgsl */ `
@group(0) @binding(3) var<storage, read> cells: array<C>;
@group(0) @binding(4) var<storage, read_write> cnt: array<u32>;
@group(0) @binding(5) var<storage, read> bodies: array<B>;
@group(0) @binding(6) var<storage, read_write> held: array<H>;
@group(0) @binding(7) var<storage, read_write> walk: array<W>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u) {
  let count = atomicLoad(&g[COUNT + lv.d]); if (id.x >= count || nodes() == 0u) { return; }
  let c = levelStart(lv.d) + id.x; let cell = cells[c];
  let root = vec2<i32>(i32(atomicLoad(&g[ROOTX])), i32(atomicLoad(&g[ROOTY])));
  var h = H(vec4<u32>(0u), vec2<i32>(2147483647), vec2<i32>(-2147483647), 0u, 0u, 0u, 0u);
  if (cell.start != NONE) {
    cnt[4u * c] = 0u;
    for (var i = 0u; i < cell.count; i++) {
      let b = bodies[cell.start + i]; let o = bitcast<vec2<u32>>(b.at - root);
      h.moment = vec4<u32>(add(h.moment.xy, mul(b.mass, o.x)), add(h.moment.zw, mul(b.mass, o.y)));
      h.low = min(h.low, b.at); h.high = max(h.high, b.at); h.mass += b.mass;
    }
  } else {
    for (var i = 0u; i < cell.kids; i++) {
      let b = held[cell.first + i];
      h.moment = vec4<u32>(add(h.moment.xy, b.moment.xy), add(h.moment.zw, b.moment.zw));
      h.low = min(h.low, b.low); h.high = max(h.high, b.high); h.mass += b.mass;
    }
  }
  held[c] = h;
  let mass = vec2<u32>(h.mass, 0u);
  let centre = root + vec2<i32>(i32(div(h.moment.xy, mass).x), i32(div(h.moment.zw, mass).x));
  walk[c] = W(centre, shr(load2(FAR), 2u * cell.depth), cell.path, h.mass, cell.rope, select(cell.start, cell.first, cell.start == NONE),
    select(cell.count, 0u, cell.start == NONE), 31u - cell.depth, 0u);
}`,

  // Each body's repulsion: a walk along the ropes, a cell far from its leaf's box as one body
  walk: HEAD + CELL + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read> walk: array<W>;
@group(0) @binding(3) var<storage, read> bodies: array<B>;
@group(0) @binding(4) var<storage, read> bodyLeaf: array<u32>;
@group(0) @binding(5) var<storage, read> held: array<H>;
@group(0) @binding(6) var<storage, read_write> push: array<vec4<u32>>;
// m v q shifted, floored and capped at 2^40
fn axis(v: u32, sign: bool, q: u32, mm: u32, right: u32, left: u32) -> vec2<u32> {
  var t = mul(v * q, mm);
  if (left > 0u) { t = shl(t, left); if (t.y >= 256u) { t = vec2<u32>(0u, 256u); } }
  if (!sign) { t = shr(t, right); if (t.y >= 256u) { return vec2<u32>(0u, 256u); } return t; }
  // The floor of a negative one: up in magnitude
  t = shr(add(t, vec2<u32>((1u << right) - 1u, 0u)), right); if (t.y >= 256u) { t = vec2<u32>(0u, 256u); }
  return neg(t);
}
fn term(d: vec2<i32>, mass: u32) -> vec4<u32> {
  let a = vec2<u32>(abs(d)); let m = max(a.x, a.y);
  if (m == 0u) { return vec4<u32>(0u); }
  let s = u32(max(i32(bits(m)) - 8, 0)); let v = a >> vec2<u32>(s);
  let q = 16777216u / (v.x * v.x + v.y * v.y);
  let me = u32(max(i32(bits(mass)) - 24, 0)); let mm = mass >> me;
  let right = u32(max(i32(s) - i32(me), 0)); let left = u32(max(i32(me) - i32(s), 0));
  return vec4<u32>(axis(v.x, d.x < 0, q, mm, right, left), axis(v.y, d.y < 0, q, mm, right, left));
}
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  if (id.x < nodes()) {
    let b = bodies[id.x]; let own = held[bodyLeaf[id.x]]; let low = own.low; let high = own.high; let key = keyOf(b.at);
    var fx = vec2<u32>(0u); var fy = vec2<u32>(0u); var pairs = 0u; var i = 0u; var steps = 0u;
    while (i != NONE) {
      steps++; if (steps > prm.cells) { fail(LOST); break; }
      let c = walk[i];
      let o = vec2<u32>(max(max(low - c.centre, c.centre - high), vec2<i32>(0)));
      let holds = all((key >> vec2<u32>(c.shift)) == c.path);
      if (!holds && less(c.farFrom, add(mul(o.x, o.x), mul(o.y, o.y)))) {
        let f = term(b.at - c.centre, c.mass); fx = add(fx, f.xy); fy = add(fy, f.zw); pairs++; i = c.rope;
      } else if (c.count > 0u) {
        for (var j = 0u; j < c.count; j++) { let o = bodies[c.first + j]; let f = term(b.at - o.at, o.mass); fx = add(fx, f.xy); fy = add(fy, f.zw); }
        pairs += c.count; i = c.rope;
      } else { i = c.first; }
    }
    push[b.index] = vec4<u32>(fx, fy);
    add_w(0u, vec2<u32>(pairs, 0u));
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, PAIRS); }
}`,

  // A node's whole force, and its swinging and twice its traction into the sums
  force: HEAD + WIDE + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<vec2<i32>>;
@group(0) @binding(3) var<storage, read> node: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read> push: array<vec4<u32>>;
@group(0) @binding(5) var<storage, read> off: array<u32>;
@group(0) @binding(6) var<storage, read> nb: array<u32>;
@group(0) @binding(7) var<storage, read_write> force: array<vec4<u32>>;
@group(0) @binding(8) var<storage, read_write> swing: array<vec2<u32>>;
// x by / 2^12, floored, within 2^60 either way
fn repelled(x: vec2<u32>, by: u32) -> vec2<u32> {
  var p = mul64(abs64(x), vec2<u32>(by, 0u)); if (minus(x)) { p = addU(p, U(4095u, 0u, 0u, 0u)); }
  var r = narrow(shrU(p, 12u)); if (r.y >= 0x10000000u) { r = vec2<u32>(0u, 0x10000000u); }
  if (minus(x)) { return neg(r); } return r;
}
fn gravity(x: i32, by: u32) -> vec2<u32> { let p = mul(u32(abs(x)), by); if (x < 0) { return sar(neg(p), 8u); } return sar(p, 8u); }
// Within 2^50 either way
fn capped(x: vec2<u32>) -> vec2<u32> { if (abs64(x).y < 0x40000u) { return x; } if (minus(x)) { return neg(vec2<u32>(0u, 0x40000u)); } return vec2<u32>(0u, 0x40000u); }
// A change of force times a mass in Q4; past 64 bits the level fails, as the sums do
fn weighed(x: vec2<u32>, mass: u32) -> vec2<u32> { let p = shrU(mul64(x, vec2<u32>(mass, 0u)), 4u); if (p.z != 0u) { fail(SUM); } return p.xy; }
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let p = pos[i]; let c = node[i]; let r = push[i];
    var sx = vec2<u32>(0u); var sy = vec2<u32>(0u);
    for (var k = off[i]; k < off[i + 1u]; k++) { let d = pos[nb[k]] - p; sx = add(sx, ext(d.x)); sy = add(sy, ext(d.y)); }
    // Weight 1: the pull is the distance, Q8 to Q16
    let fx = capped(add(sub(repelled(r.xy, c.y), gravity(p.x, c.z)), shl(sx, 8u))); let fy = capped(add(sub(repelled(r.zw, c.y), gravity(p.y, c.z)), shl(sy, 8u)));
    let o = force[i]; force[i] = vec4<u32>(fx, fy);
    let s = weighed(norm(sub(o.xy, fx), sub(o.zw, fy)), c.x);
    swing[i] = s; add_w(0u, s); add_w(2u, weighed(norm(add(o.xy, fx), add(o.zw, fy)), c.x));
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, SWING); out(2u, TRACT); }
}`,

  // Fast motion's global speed and efficiency, in 128 bits
  speed: HEAD + WIDE + G(1) + /* wgsl */ `
fn least(a: U, b: U) -> U { if (lessU(b, a)) { return b; } return a; }
fn most(a: U, b: U) -> U { if (lessU(a, b)) { return b; } return a; }
@compute @workgroup_size(1) fn main() {
  if (nodes() == 0u) { return; }
  let swinging = load2(SWING); let twice = load2(TRACT); let traction = shr(twice, 1u);
  for (var i = SWING; i < SWING + 4u; i++) { atomicStore(&g[i], 0u); }
  let one = U(ONE, 0u, 0u, 0u); let minEff = U(3277u, 0u, 0u, 0u); let end = U(NONE, 0xffffffu, 0u, 0u);
  var eff = u(load2(EFF)); var speed = u(load2(SPEED));
  var jitter = shrU(divU(mulU(u(traction), vec2<u32>(prm.optimal, 0u)), u(mul(prm.n, prm.n))), 16u);
  jitter = most(U(prm.optimalRoot, 0u, 0u, 0u), least(jitter, U(10u * ONE, 0u, 0u, 0u)));
  if (less(twice, swinging)) { if (lessU(minEff, eff)) { eff = shrU(eff, 1u); } jitter = most(jitter, one); }
  let still = all(swinging == vec2<u32>(0u)); var target_ = U(0u);
  if (!still) { target_ = divU(mulU(mulU(jitter, eff.xy), traction), u(swinging)); }
  if (lessU(mulU(jitter, traction), shlU(u(swinging), 16u))) { if (lessU(minEff, eff)) { eff = shrU(mulU(eff, vec2<u32>(45875u, 0u)), 16u); } }
  else if (lessU(speed, U(0u, 1000u, 0u, 0u))) { eff = shrU(mulU(eff, vec2<u32>(85197u, 0u)), 16u); }
  let half = shrU(speed, 1u);
  if (still) { speed = addU(speed, half); }
  else if (lessU(target_, speed)) { speed = target_; }
  else { speed = addU(speed, least(subU(target_, speed), half)); }
  eff = least(eff, end); speed = least(speed, end);
  atomicStore(&g[SPEED], speed.x); atomicStore(&g[SPEED + 1u], speed.y); atomicStore(&g[EFF], eff.x); atomicStore(&g[EFF + 1u], eff.y);
}`,

  move: HEAD + WIDE + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read_write> pos: array<vec2<i32>>;
@group(0) @binding(3) var<storage, read> force: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read> swing: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read_write> rest: array<vec2<u32>>;
// f times a step (Q32, or Q16 when not fine) in Q32 of a position unit, plus the rest: two's complement
fn by(f: vec2<u32>, step: vec2<u32>, fine: bool, rest: u32) -> U {
  var p = mul64(abs64(f), step); if (minus(f)) { p = subU(U(0u), p); }
  if (fine) { p = U((p.x >> 16u) | (p.y << 16u), (p.y >> 16u) | (p.z << 16u), (p.z >> 16u) | (p.w << 16u), bitcast<u32>(bitcast<i32>(p.w) >> 16u)); }
  return addU(p, U(rest, 0u, 0u, 0u));
}
// The whole units of \`by\`, within 2^29 either way: past that a position is at its end
fn units(p: U) -> i32 {
  let x = bitcast<i32>((p.x >> 24u) | (p.y << 8u)); let sign = bitcast<u32>(x >> 31u);
  let fits = ((p.y >> 24u) | (p.z << 8u)) == sign && ((p.z >> 24u) | (p.w << 8u)) == sign;
  return clamp(select(select(536870912, -536870912, p.w >= 0x80000000u), x, fits), -536870912, 536870912);
}
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let f = force[i]; let speed = load2(SPEED);
    let sq = mul64(speed, swing[i]); let root = isqrt(select(sq.yz, vec2<u32>(NONE), sq.w != 0u));
    let damp = add(vec2<u32>(ONE, 0u), shl(vec2<u32>(root, 0u), 8u));
    var step = vec2<u32>(0u);
    if (speed.y < 0x10000u) { step = div(shl(speed, 16u), damp); } else { step = narrow(divU(shlU(u(speed), 16u), u(damp))); }
    // All 32 fraction bits for a step below 2^-6, the upper 16 for a longer one
    let fine = step.y == 0u && step.x < 0x4000000u;
    if (!fine) { step = shr(step, 16u); if (step.y >= 256u) { step = vec2<u32>(0u, 256u); } }
    let x = by(f.xy, step, fine, rest[i].x); let y = by(f.zw, step, fine, rest[i].y);
    rest[i] = vec2<u32>(x.x & 0xffffffu, y.x & 0xffffffu);
    pos[i] = clamp(pos[i] + vec2<i32>(units(x), units(y)), vec2<i32>(-PMAX), vec2<i32>(PMAX));
    add_w(0u, narrow(shrU(mul64(norm(f.xy, f.zw), step), select(16u, 32u, fine))));
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, MOVED); }
}`,

  length: HEAD + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<vec2<i32>>;
@group(0) @binding(3) var<storage, read> off: array<u32>;
@group(0) @binding(4) var<storage, read> nb: array<u32>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let p = pos[i]; var s = vec2<u32>(0u);
    for (var k = off[i]; k < off[i + 1u]; k++) { let j = nb[k]; if (j > i) { let d = vec2<u32>(abs(pos[j] - p)); s = add(s, vec2<u32>(isqrt(add(mul(d.x, d.x), mul(d.y, d.y))), 0u)); } }
    add_w(0u, s);
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, LENGTH); }
}`,

  // The iteration's units into `costs`, then `LevelStop`'s test, the cap and the allowance
  end: HEAD + WIDE + G(1) + /* wgsl */ `
@group(0) @binding(2) var<storage, read_write> costs: array<vec2<u32>>;
fn take(at: u32) -> vec2<u32> { return vec2<u32>(atomicExchange(&g[at], 0u), atomicExchange(&g[at + 1u], 0u)); }
@compute @workgroup_size(1) fn main() {
  if (nodes() == 0u) { return; }
  let moved = take(MOVED); let length = take(LENGTH); let cost = add(take(PAIRS), vec2<u32>(prm.n + prm.edges, 0u));
  let iteration = atomicAdd(&g[ITER], 1u); costs[iteration] = cost;
  let spent = add(load2(SPENT), cost); atomicStore(&g[SPENT], spent.x); atomicStore(&g[SPENT + 1u], spent.y);
  var mean = div(length, vec2<u32>(max(prm.edges, 1u), 0u)); if (all(mean == vec2<u32>(0u))) { mean = vec2<u32>(prm.unit, 0u); }
  let settled = lessU(shlU(u(moved), 8u), mulU(u(mul(prm.tolerance, prm.n)), mean));
  if (settled) { atomicStore(&g[SETTLED], 1u); }
  if (settled || iteration + 1u >= prm.cap || !less(spent, prm.allowance)) { atomicStore(&g[DONE], 1u); }
}`,
};
