// The iterations of `classic` and `multilevel` and the descent of `stress` on integers in WGSL, in the plane and in
// space: the same bytes as `FixedClassic` and `FixedSpring` (crates/kosmeo-multilevel) over the tree of kosmeo-fixed, and
// as `Sgd` (crates/kosmeo-energy). Every sum is exact, so the
// order the GPU adds in never shows. 64-bit values are two words, the low one first (vec2<u32>), 128-bit ones four (U).
// What a kernel can't hold raises a flag in ERR; the driver then gives the level up and the CPU runs it. Once ERR or
// DONE is set every later kernel does nothing.

/** How many axes a level has. */
export type Axes = 2 | 3;
/** Invocations per workgroup of the kernels that run once per node or cell. */
export const GROUP = 256;
/** The flag of a tree deeper than the dispatches went. */
export const DEEP = 2;
/** The places in `g` (32-bit words) the driver reads or sets; `low` and `centre` have one per axis. */
export const AT = { low: 0, error: 7, speed: 20, efficiency: 22, centre: 24, iterations: 80, spent: 82, settled: 84, done: 85, energy: 90 };
/** The length of `g`. */
export const GLOBALS = 104;
/** The words of a cell in each of its buffers, and of a body: the structs in `CELL`. */
export const WORDS = { 2: { cells: 8, held: 10, walk: 12, bodies: 4 }, 3: { cells: 12, held: 16, walk: 16, bodies: 8 } };

const SCALARS = /* wgsl */ `
// The driver's own eight words, then the job's constants in their order (FixedClassic::job)
struct P {
  n: u32, depth: u32, cells: u32, edges: u32, massBits: u32, a: u32, b: u32, c: u32,
  flags: u32, theta: u32, separation: u32, pullBits: u32, degreeBits: u32, pointPull: u32, pointMass: u32, pointRepel: u32, pointGravity: u32,
  lift: i32, fine: u32, tractionBy: u32, tractionShift: i32, convergenceBy: u32, convergenceShift: i32, cap: u32, tolerance: u32, unit: u32,
  // The first step of a spring level
  slow: vec2<u32>, optimal: vec2<u32>, optimalRoot: vec2<u32>, one: vec2<u32>, root: vec2<u32>, unscale: vec2<u32>, allowance: vec2<u32>,
};
@group(0) @binding(0) var<uniform> prm: P;
// One word per axis from LOW, HIGH, ROOT and CENTRE, two from PLACES
const LOW = 0u; const K = 3u; const HIGH = 4u; const ERR = 7u; const ROOT = 8u;
const MOVED = 12u; const LENGTH = 16u; const PAIRS = 18u; const SPEED = 20u; const EFF = 22u;
// A spring level's step and its better iterations are in SPEED and EFF, its last energy in TRACT
const CENTRE = 24u; const PLACES = 96u;
const CURSOR = 32u; const UP = 33u; const OVER = 34u; const FAR = 36u; const DROP = 38u; const COUNT = 40u;
const ITER = 80u; const SPENT = 82u; const SETTLED = 84u; const DONE = 85u; const SWING = 86u; const TRACT = 90u;
const NONE = 0xffffffffu; const LEAF = 8u; const ONE = 65536u; const PMAX = 268435456;
const DEEP = ${DEEP}u; const FULL = 4u; const LOST = 16u; const WIDE = 64u; const SUM = 512u;
fn bits(x: u32) -> u32 { return 32u - countLeadingZeros(x); }
fn bits64(x: vec2<u32>) -> u32 { return select(bits(x.x), 32u + bits(x.y), x.y != 0u); }
fn add(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> { let lo = a.x + b.x; return vec2<u32>(lo, a.y + b.y + select(0u, 1u, lo < a.x)); }
fn neg(a: vec2<u32>) -> vec2<u32> { let lo = ~a.x + 1u; return vec2<u32>(lo, ~a.y + select(0u, 1u, lo == 0u)); }
fn sub(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> { return vec2<u32>(a.x - b.x, a.y - b.y - select(0u, 1u, a.x < b.x)); }
fn less(a: vec2<u32>, b: vec2<u32>) -> bool { return a.y < b.y || (a.y == b.y && a.x < b.x); }
fn minus(a: vec2<u32>) -> bool { return a.y >= 0x80000000u; }
fn abs64(a: vec2<u32>) -> vec2<u32> { if (minus(a)) { return neg(a); } return a; }
fn signed(x: vec2<u32>, negative: bool) -> vec2<u32> { if (negative) { return neg(x); } return x; }
fn within(x: vec2<u32>, end: vec2<u32>) -> vec2<u32> { if (less(end, abs64(x))) { return signed(end, minus(x)); } return x; }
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
fn mulUU(a: U, b: U) -> U {
  if (bitsU(a) + bitsU(b) > 127u) { fail(WIDE); }
  return addU(mulU(a, b.xy), U(0u, 0u, mul64(a.xy, b.zw).xy));
}
fn take4(at: u32) -> U { var r: U; for (var i = 0u; i < 4u; i++) { r[i] = atomicExchange(&g[at + i], 0u); } return r; }
// Saturated to 64 bits
fn narrow(a: U) -> vec2<u32> { return select(a.xy, vec2<u32>(NONE), (a.z | a.w) != 0u); }
`;

// Exact 64-bit sums: first over a workgroup, then that into `g`. A sum past 64 bits fails the level
const SUMS = /* wgsl */ `
var<workgroup> acc: array<atomic<u32>, 8>;
fn high(old: u32, by: u32, carry: u32) { if (by > NONE - carry || old > NONE - (by + carry)) { fail(SUM); } }
fn add_w(at: u32, v: vec2<u32>) { let old = atomicAdd(&acc[at], v.x); let c = select(0u, 1u, old + v.x < old); if ((v.y | c) != 0u) { high(atomicAdd(&acc[at + 1u], v.y + c), v.y, c); } }
fn out(at: u32, to: u32) {
  let v = vec2<u32>(atomicLoad(&acc[at]), atomicLoad(&acc[at + 1u]));
  let old = atomicAdd(&g[to], v.x); let c = select(0u, 1u, old + v.x < old); if ((v.y | c) != 0u) { high(atomicAdd(&g[to + 1u], v.y + c), v.y, c); }
}
`;

// The same in 128 bits
const SUMS4 = /* wgsl */ `
fn add_w4(at: u32, v: U) {
  var c = 0u;
  for (var i = 0u; i < 4u; i++) { let t = v[i] + c; let over = t < c; if (t == 0u) { c = select(0u, 1u, over); continue; } let old = atomicAdd(&acc[at + i], t); c = select(0u, 1u, old + t < old); }
}
fn out4(at: u32, to: u32) {
  var c = 0u;
  for (var i = 0u; i < 4u; i++) { let t = atomicLoad(&acc[at + i]) + c; let over = t < c; if (t == 0u) { c = select(0u, 1u, over); continue; } let old = atomicAdd(&g[to + i], t); c = select(0u, 1u, old + t < old); }
}
`;


const LEVEL = (binding: number) => /* wgsl */ `
struct L { d: u32, a: u32, b: u32, c: u32 }; @group(0) @binding(${binding}) var<uniform> lv: L;
fn levelStart(d: u32) -> u32 { var s = 0u; for (var i = 0u; i < d; i++) { s += atomicLoad(&g[COUNT + i]); } return s; }
`;

// `Pace` and `Factor`: what keeps a node's speed whatever the weights' scales
const PACE = /* wgsl */ `
// x / 2^by, or times 2^-by, saturated to 64 bits
fn shifted(x: U, by: i32) -> vec2<u32> {
  if (by >= 128 || bitsU(x) == 0u) { return vec2<u32>(0u); }
  if (by >= 0) { return narrow(shrU(x, u32(by))); }
  if (bitsU(x) + u32(-by) > 128u) { return vec2<u32>(NONE); }
  return narrow(shlU(x, u32(-by)));
}
// 1 + sqrt(x), both in the pull's scale
fn damped(x: U) -> vec2<u32> {
  var root = U(0u);
  if (prm.fine == 0u) { root = shlU(U(isqrt(narrow(x)), 0u, 0u, 0u), 8u); }
  else { var s = max(bitsU(x), 64u) - 64u; s += s & 1u; root = shlU(U(isqrt(narrow(shrU(x, s))), 0u, 0u, 0u), s / 2u); }
  let d = narrow(addU(u(prm.one), shrU(mulU(root, prm.root), 16u))); return select(d, vec2<u32>(1u, 0u), all(d == vec2<u32>(0u)));
}
`;

// `ln_1p_q16`, with its table of log2(1 + i / 128) in Q20
const LOG = /* wgsl */ `
const LOG2 = array<u32, 129>(
  0, 11773, 23454, 35047, 46551, 57968, 69300, 80547, 91711, 102794, 113796, 124719, 135563, 146330, 157021,
  167637, 178179, 188648, 199045, 209372, 219628, 229815, 239934, 249985, 259971, 269891, 279746, 289537, 299266,
  308932, 318537, 328082, 337566, 346991, 356359, 365668, 374920, 384117, 393257, 402343, 411375, 420353, 429278,
  438150, 446971, 455741, 464460, 473129, 481749, 490320, 498843, 507318, 515745, 524126, 532461, 540750, 548995,
  557194, 565349, 573460, 581529, 589554, 597537, 605478, 613378, 621236, 629054, 636832, 644570, 652269, 659928,
  667549, 675132, 682677, 690185, 697655, 705089, 712487, 719848, 727174, 734464, 741720, 748941, 756127, 763280,
  770399, 777484, 784537, 791557, 798544, 805500, 812423, 819315, 826176, 833005, 839804, 846573, 853311, 860020,
  866699, 873348, 879969, 886561, 893124, 899658, 906165, 912644, 919095, 925518, 931915, 938284, 944627, 950944,
  957234, 963498, 969736, 975949, 982136, 988298, 994435, 1000547, 1006635, 1012698, 1018737, 1024752, 1030743,
  1036711, 1042655, 1048576
);
fn ln1p(x: vec2<u32>) -> u32 {
  var y = add(x, vec2<u32>(ONE, 0u)); if (less(y, x)) { y = vec2<u32>(NONE); }
  let top = bits64(y) - 1u; let fraction = shl(shl(y, 63u - top), 1u).y; let i = fraction >> 25u; let r = (fraction >> 9u) & 0xffffu;
  let log2 = ((top - 16u) << 20u) + LOG2[i] + (((LOG2[i + 1u] - LOG2[i]) * r + 0x8000u) >> 16u);
  return add(mul(log2, 2977044472u), vec2<u32>(0u, 8u)).y >> 4u;
}
`;


/** Each kernel's WGSL for a level of so many axes, its entry point `main`, its variables named as the driver's buffers. */
export function kernels(axes: Axes): Record<string, string> {
  return (written[axes] ??= write(axes));
}
const written: { [axes in Axes]?: Record<string, string> } = {};

function write(D: Axes): Record<string, string> {
  // One line per axis, or a list of one expression each
  const each = (text: (k: number) => string, between = "\n    "): string => Array.from({ length: D }, (_, k) => text(k)).join(between);
  const list = (text: (k: number) => string): string => each(text, ", ");
  const KIDS = 2 ** D;

  const HEAD = SCALARS + /* wgsl */ `
alias V = vec${D}<i32>; alias N = vec${D}<u32>; alias F = array<vec2<u32>, ${D}>; alias R = array<u32, ${D}>;
// A place as the buffers hold it: a vec3 there would take four words
alias S = ${D === 2 ? "vec2<i32>" : "array<i32, 3>"};
fn placeOf(s: S) -> V { return V(${list((k) => `s[${k}]`)}); }
fn stored(p: V) -> S { return S(${list((k) => `p[${k}]`)}); }
fn both(a: F, b: F) -> F { return F(${list((k) => `add(a[${k}], b[${k}])`)}); }
fn change(a: F, b: F) -> F { return F(${list((k) => `sub(a[${k}], b[${k}])`)}); }
fn wide(v: V) -> F { return F(${list((k) => `ext(v[${k}])`)}); }
fn largest(a: N) -> u32 { return ${D === 2 ? "max(a.x, a.y)" : "max(max(a.x, a.y), a.z)"}; }
// Exact for axes below 2^31
fn squares(a: N) -> vec2<u32> { var s = mul(a.x, a.x); ${each((k) => (k ? `s = add(s, mul(a[${k}], a[${k}]));` : ""), " ")} return s; }
fn norm(f: F) -> vec2<u32> {
  var a = F(${list((k) => `abs64(f[${k}])`)}); let s = max(bits64(${each((k) => `a[${k}]`, " | ")}), 31u) - 31u;
  if (s > 0u) { ${each((k) => `a[${k}] = shr(a[${k}], s);`, " ")} }
  return shl(vec2<u32>(isqrt(squares(N(${list((k) => `a[${k}].x`)}))), 0u), s);
}
`;

  const G = (binding: number) => /* wgsl */ `@group(0) @binding(${binding}) var<storage, read_write> g: array<atomic<u32>>;
fn fail(code: u32) { atomicOr(&g[ERR], code); }
fn load2(at: u32) -> vec2<u32> { return vec2<u32>(atomicLoad(&g[at]), atomicLoad(&g[at + 1u])); }
fn loadN(at: u32) -> N { return N(${list((k) => `atomicLoad(&g[at + ${k}u])`)}); }
// How many nodes this dispatch is over: none once the level ended or failed
fn nodes() -> u32 { return select(prm.n, 0u, (atomicLoad(&g[DONE]) | atomicLoad(&g[ERR])) != 0u); }
// A node's place in the root cell, 31 bits of a fraction of its side per axis: bit 30 - d is its half at depth d
fn keyOf(at: V) -> N {
  let o = (bitcast<N>(at) - loadN(ROOT)) << N(atomicLoad(&g[UP]));
  let by = atomicLoad(&g[OVER]); return N(${list((k) => `mul(o[${k}], by).y`)});
}
`;

  // A cell while the tree is built (top down), what it holds (bottom up), and as the walk reads it: its mass there is
  // the 24 leading bits, `lead` the bits below them. Ordered so that a vec3 leaves few gaps; `WORDS` has their sizes
  const CELL = /* wgsl */ `
struct C { path: N, count: u32, depth: u32, first: u32, kids: u32, rope: u32, start: u32 };
struct H { moment: F, mass: vec2<u32>, low: V, high: V };
struct W { centre: V, path: N, mass: u32, rope: u32, farFrom: vec2<u32>, first: u32, count: u32, shift: u32, lead: u32 };
struct B { at: V, mass: u32, index: u32 };
const KIDS = ${KIDS}u;
`;

  // A batch of a descent over the job's own words, and `kosmeo_fixed::part`: its pairs touch no node twice
  const BATCH = HEAD + /* wgsl */ `
// Where the batch's distances or pairs are in the job, the first distance's number, how many nodes or pairs, its shares
struct Batch { list: u32, first: u32, count: u32, shares: u32, round: u32, unit: u32, pivot: u32, pad: u32 };
@group(0) @binding(0) var<uniform> batch: Batch;
@group(0) @binding(1) var<storage, read> job: array<u32>;
@group(0) @binding(2) var<storage, read_write> pos: array<S>;
// What brings node a towards hops from node b by the share of what they are off
fn part(a: u32, b: u32, hops: u32, share: u32) -> V {
  var along = placeOf(pos[a]) - placeOf(pos[b]); var apart = isqrt(squares(N(abs(along))));
  let by = i32(hops * batch.unit) - i32(apart);
  if (apart == 0u) {
    let turn = (a * 31u + b + batch.round) * 0x9E3779B9u;
    along = V(${list((k) => `i32((turn >> ${8 * k}u) & 0xffu) * 2 - 255`)}); apart = isqrt(squares(N(abs(along))));
  }
  let pull = div(shl(mul(u32(abs(by)), share), 14u), vec2<u32>(apart, 0u)); let way = N(abs(along));
  let size = V(${list((k) => `i32(shr(mul32(pull, way[${k}]), 30u).x)`)});
  return select(-size, size, (along < V(0)) == vec${D}<bool>(by < 0));
}
fn shift(i: u32, by: V) { pos[i] = stored(clamp(placeOf(pos[i]) + by, V(-PMAX), V(PMAX))); }
`;

  // What the two moves share
  const STRIDE = /* wgsl */ `
@group(0) @binding(2) var<storage, read_write> pos: array<S>;
@group(0) @binding(3) var<storage, read> force: array<F>;
@group(0) @binding(4) var<storage, read_write> rest: array<R>;
// A speed (Q32) over a damping (Q16)
fn over(speed: vec2<u32>, damp: vec2<u32>) -> vec2<u32> { if (speed.y < 0x10000u) { return div(shl(speed, 16u), damp); } return narrow(divU(shlU(u(speed), 16u), u(damp))); }
// f times a step (Q32, or Q16 when not fine) in Q32 of a position unit, plus the rest: two's complement
fn by(f: vec2<u32>, step: vec2<u32>, fine: bool, rest: u32) -> U {
  var p = mul64(abs64(f), step); if (minus(f)) { p = subU(U(0u), p); }
  if (fine) { p = U((p.x >> 16u) | (p.y << 16u), (p.y >> 16u) | (p.z << 16u), (p.z >> 16u) | (p.w << 16u), bitcast<u32>(bitcast<i32>(p.w) >> 16u)); }
  return addU(p, U(rest, 0u, 0u, 0u));
}
// The whole units of it, within 2^29 either way: past that a position is at its end
fn units(p: U) -> i32 {
  let x = bitcast<i32>((p.x >> 24u) | (p.y << 8u)); let sign = bitcast<u32>(x >> 31u);
  let fits = ((p.y >> 24u) | (p.z << 8u)) == sign && ((p.z >> 24u) | (p.w << 8u)) == sign;
  return clamp(select(select(536870912, -536870912, p.w >= 0x80000000u), x, fits), -536870912, 536870912);
}
// Moves node i by a step (Q32) along its force
fn stride(i: u32, q32: vec2<u32>) {
  let f = force[i]; var step = q32;
  // All 32 fraction bits for a step below 2^-6, the upper 16 for a longer one
  let fine = step.y == 0u && step.x < 0x4000000u;
  if (!fine) { step = shr(step, 16u); if (step.y >= 256u) { step = vec2<u32>(0u, 256u); } }
  var p = placeOf(pos[i]); var r = rest[i];
  ${each((k) => `let x${k} = by(f[${k}], step, fine, r[${k}]); p[${k}] += units(x${k}); r[${k}] = x${k}.x & 0xffffffu;`, "\n  ")}
  rest[i] = r; pos[i] = stored(clamp(p, V(-PMAX), V(PMAX)));
  add_w(0u, narrow(shrU(mul64(norm(f), step), select(16u, 32u, fine))));
}
`;

  return {
    // Every node at least two hops from a pivot moves by it; the pivot and its neighbours stay
    pull: BATCH + /* wgsl */ `
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x; if (i >= batch.count) { return; }
  let at = batch.first + i; let hops = (job[batch.list + at / 2u] >> (16u * (at & 1u))) & 0xffffu;
  if (hops >= 2u && hops != 0xffffu) { shift(i, part(i, batch.pivot, hops, job[batch.shares + hops])); }
}`,

    // Both ends of each pair move: an edge at the batch's first share, the leaves of a hub, two hops apart, at theirs
    part: BATCH + /* wgsl */ `
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= batch.count) { return; }
  let at = batch.list + 3u * id.x; let a = job[at]; let b = job[at + 1u]; let place = job[at + 2u];
  let by = part(a, b, 1u + min(place, 1u), job[batch.shares + place]); shift(a, by); shift(b, -by);
}`,

    // The bounding box, biased to unsigned so one atomic type serves
    bbox: HEAD + G(1) + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<S>;
var<workgroup> box: array<atomic<u32>, ${2 * D}>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  if (t == 0u) { ${each((k) => `atomicStore(&box[${k}], NONE);`, " ")} }
  workgroupBarrier();
  if (id.x < nodes()) {
    let p = bitcast<N>(placeOf(pos[id.x])) ^ N(0x80000000u);
    ${each((k) => `atomicMin(&box[${k}], p[${k}]); atomicMax(&box[${D + k}], p[${k}]);`)}
  }
  workgroupBarrier();
  if (t == 0u) {
    ${each((k) => `atomicMin(&g[LOW + ${k}u], atomicLoad(&box[${k}])); atomicMax(&g[HIGH + ${k}u], atomicLoad(&box[${D + k}]));`)}
  }
}`,

    // The root cell; resets the box, the cell counts and the bodies' cursor
    root: HEAD + CELL + G(1) + /* wgsl */ `
@group(0) @binding(2) var<storage, read_write> cells: array<C>;
@compute @workgroup_size(1) fn main() {
  if (nodes() == 0u) { return; }
  let low = loadN(LOW); let extent = largest(loadN(HIGH) - low); let k = bits(extent);
  let corner = low ^ N(0x80000000u);
  atomicStore(&g[K], k);
  ${each((k) => `atomicStore(&g[ROOT + ${k}u], corner[${k}]); atomicStore(&g[LOW + ${k}u], NONE); atomicStore(&g[HIGH + ${k}u], 0u);`, "\n  ")}
  atomicStore(&g[COUNT], 1u); for (var i = 1u; i < ITER - COUNT; i++) { atomicStore(&g[COUNT + i], 0u); }
  atomicStore(&g[CURSOR], 0u);
  let side = extent + 1u; let up = countLeadingZeros(side);
  atomicStore(&g[UP], up); atomicStore(&g[OVER], div(vec2<u32>(NONE, 0x7fffffffu), vec2<u32>(side << up, 0u)).x);
  // What keeps a moment in 64 bits
  atomicStore(&g[DROP], max(prm.massBits + k, 64u) - 64u);
  // side^2 2^16 / theta^2 in two steps of 64 bits; under theta 0 nothing is far
  var far = vec2<u32>(NONE); let theta2 = prm.theta * prm.theta;
  if (theta2 > 0u) {
    let s2 = mul(side, side); let t = vec2<u32>(theta2, 0u); let q = div(s2, t);
    if (q.y < 0x10000u) { far = add(shl(q, 16u), div(shl(sub(s2, mul32(q, theta2)), 16u), t)); }
  }
  atomicStore(&g[FAR], far.x); atomicStore(&g[FAR + 1u], far.y);
  let leaf = prm.n <= LEAF || k == 0u;
  cells[0] = C(N(0u), prm.n, 0u, 0u, 0u, NONE, select(NONE, 0u, leaf));
}`,

    // Each node moves to its cell of depth d: into the leaf's bodies, or its child of it is counted
    split: HEAD + CELL + G(2) + LEVEL(1) + /* wgsl */ `
@group(0) @binding(3) var<storage, read> pos: array<S>;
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
  let cell = cells[c]; let p = placeOf(pos[i]);
  if (cell.start != NONE) {
    let at = cell.start + atomicAdd(&cnt[KIDS * c], 1u);
    bodies[at] = B(p, node[i].x, i); bodyLeaf[at] = c; slot[i] = NONE; return;
  }
  if (lv.d == prm.depth) { fail(DEEP); slot[i] = NONE; return; }
  let q = (keyOf(p) >> N(30u - lv.d)) & N(1u);
  let s = KIDS * c + ${each((k) => `${2 ** (D - 1 - k)}u * q[${k}]`, " + ")};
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
  var n: array<u32, KIDS>; var m = 0u;
  for (var q = 0u; q < KIDS; q++) { n[q] = cnt[KIDS * c + q]; cnt[KIDS * c + q] = 0u; m += select(0u, 1u, n[q] > 0u); }
  let first = base + count + atomicAdd(&g[COUNT + lv.d + 1u], m);
  if (first + m > prm.cells) { fail(FULL); return; }
  cells[c].first = first; cells[c].kids = m;
  let k = atomicLoad(&g[K]) - lv.d - 1u; var at = first;
  for (var q = 0u; q < KIDS; q++) {
    if (n[q] == 0u) { continue; }
    var start = NONE;
    if (n[q] <= LEAF || k == 0u) { start = atomicAdd(&g[CURSOR], n[q]); }
    kid[KIDS * c + q] = at;
    cells[at] = C(2u * cell.path + N(${list((k) => `(q >> ${D - 1 - k}u) & 1u`)}), n[q], lv.d + 1u, 0u, 0u,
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
  let root = bitcast<V>(loadN(ROOT));
  var h = H(F(), vec2<u32>(0u), V(2147483647), V(-2147483647));
  let drop = atomicLoad(&g[DROP]);
  if (cell.start != NONE) {
    cnt[KIDS * c] = 0u;
    for (var i = 0u; i < cell.count; i++) {
      let b = bodies[cell.start + i]; let o = bitcast<N>(b.at - root) >> N(drop);
      h.moment = both(h.moment, F(${list((k) => `mul(b.mass, o[${k}])`)}));
      h.low = min(h.low, b.at); h.high = max(h.high, b.at); h.mass = add(h.mass, vec2<u32>(b.mass, 0u));
    }
  } else {
    for (var i = 0u; i < cell.kids; i++) {
      let b = held[cell.first + i];
      h.moment = both(h.moment, b.moment);
      h.low = min(h.low, b.low); h.high = max(h.high, b.high); h.mass = add(h.mass, b.mass);
    }
  }
  held[c] = h;
  let centre = root + bitcast<V>(N(${list((k) => `div(h.moment[${k}], h.mass).x`)}) << N(drop));
  let lead = max(bits64(h.mass), 24u) - 24u; let far = load2(FAR);
  walk[c] = W(centre, cell.path, shr(h.mass, lead).x, cell.rope, select(shr(far, 2u * cell.depth), far, all(far == vec2<u32>(NONE))),
    select(cell.start, cell.first, cell.start == NONE), select(cell.count, 0u, cell.start == NONE), 31u - cell.depth, lead);
}`,

    // Each body's repulsion: a walk along the ropes, a cell far from its leaf's box as one body
    walk: HEAD + CELL + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read> walk: array<W>;
@group(0) @binding(3) var<storage, read> bodies: array<B>;
@group(0) @binding(4) var<storage, read> bodyLeaf: array<u32>;
@group(0) @binding(5) var<storage, read> held: array<H>;
@group(0) @binding(6) var<storage, read_write> push: array<F>;
// m v q shifted, floored and capped at 2^40
fn axis(v: u32, sign: bool, q: u32, mm: u32, right: u32, left: u32) -> vec2<u32> {
  var t = mul(v * q, mm);
  if (left > 0u) { if (left >= 40u || less(shr(vec2<u32>(0u, 256u), left), t)) { t = vec2<u32>(0u, 256u); } else { t = shl(t, left); } }
  if (!sign) { t = shr(t, right); if (t.y >= 256u) { return vec2<u32>(0u, 256u); } return t; }
  // The floor of a negative one: up in magnitude
  t = shr(add(t, vec2<u32>((1u << right) - 1u, 0u)), right); if (t.y >= 256u) { t = vec2<u32>(0u, 256u); }
  return neg(t);
}
// The pull of a body of mm 2^me, mm below 2^24
fn term(d: V, mm: u32, me: u32) -> F {
  let a = N(abs(d)); let m = largest(a);
  if (m == 0u) { return F(); }
  let s = u32(max(i32(bits(m)) - 8, 0)); let v = a >> N(s);
  let q = 16777216u / dot(v, v);
  let right = u32(max(i32(s) - i32(me), 0)); let left = u32(max(i32(me) - i32(s), 0));
  return F(${list((k) => `axis(v[${k}], d[${k}] < 0, q, mm, right, left)`)});
}
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  if (id.x < nodes()) {
    let b = bodies[id.x]; let own = bodyLeaf[id.x]; let low = held[own].low; let high = held[own].high; let key = keyOf(b.at);
    var f = F(); var pairs = 0u; var i = 0u; var steps = 0u;
    while (i != NONE) {
      steps++; if (steps > prm.cells) { fail(LOST); break; }
      let c = walk[i];
      let o = N(max(max(low - c.centre, c.centre - high), V(0)));
      let holds = all((key >> N(c.shift)) == c.path);
      if (!holds && less(c.farFrom, squares(o))) {
        f = both(f, term(b.at - c.centre, c.mass, c.lead)); pairs++; i = c.rope;
      } else if (c.count > 0u) {
        for (var j = 0u; j < c.count; j++) { let o = bodies[c.first + j]; f = both(f, term(b.at - o.at, o.mass, 0u)); }
        pairs += c.count; i = c.rope;
      } else { i = c.first; }
    }
    push[b.index] = f;
    add_w(0u, vec2<u32>(pairs, 0u));
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, PAIRS); }
}`,

    // A node's whole force, and its swinging and twice its traction into the sums
    force: HEAD + WIDE + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<S>;
@group(0) @binding(3) var<storage, read> node: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read> push: array<F>;
@group(0) @binding(5) var<storage, read> off: array<u32>;
@group(0) @binding(6) var<storage, read> nb: array<u32>;
@group(0) @binding(7) var<storage, read_write> force: array<F>;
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
    let p = placeOf(pos[i]); let c = node[i]; let r = push[i];
    var sum = F();
    for (var k = off[i]; k < off[i + 1u]; k++) { sum = both(sum, wide(placeOf(pos[nb[k]]) - p)); }
    // Weight 1: the pull is the distance, Q8 to Q16
    let f = F(
      ${each((k) => `capped(add(sub(repelled(r[${k}], c.y), gravity(p[${k}], c.z)), shl(sum[${k}], 8u)))`, ",\n      ")}
    );
    let old = force[i]; force[i] = f;
    let s = weighed(norm(change(old, f)), c.x);
    swing[i] = s; add_w(0u, s); add_w(2u, weighed(norm(both(old, f)), c.x));
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, SWING); out(2u, TRACT); }
}`,

    // ... under any of the options. For smooth motion the node's damping and traction go to `swing` instead
    forceAny: HEAD + WIDE + G(1) + SUMS + SUMS4 + PACE + LOG + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<S>;
@group(0) @binding(3) var<storage, read> node: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read> push: array<F>;
@group(0) @binding(5) var<storage, read> off: array<u32>;
@group(0) @binding(6) var<storage, read> nb: array<u32>;
@group(0) @binding(7) var<storage, read> pulls: array<u32>;
@group(0) @binding(8) var<storage, read_write> force: array<F>;
@group(0) @binding(9) var<storage, read_write> swing: array<vec4<u32>>;
// x by / 2^s, floored, within 2^60 either way
fn repelled(x: vec2<u32>, by: u32, s: u32) -> vec2<u32> {
  var p = mul64(abs64(x), vec2<u32>(by, 0u)); if (minus(x)) { p = addU(p, subU(shlU(U(1u, 0u, 0u, 0u), s), U(1u, 0u, 0u, 0u))); }
  return signed(min64(narrow(shrU(p, s)), vec2<u32>(0u, 0x10000000u)), minus(x));
}
fn min64(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> { if (less(b, a)) { return b; } return a; }
fn gravity(p: V, by: u32) -> F {
  let s = prm.pointGravity - 8u;
  var f = F(${list((k) => `sar(signed(mul(u32(abs(p[${k}])), by), p[${k}] < 0), s)`)});
  if ((prm.flags & 1u) != 0u) { return f; }
  // The same whatever the distance
  let d = norm(wide(p)); if (all(d == vec2<u32>(0u))) { return F(); }
  ${each((k) => `f[${k}] = signed(div(shl(abs64(f[${k}]), 8u), d), minus(f[${k}]));`, "\n  ")}
  return f;
}
// A pull (Q16) over the distance, for LinLog: a blend towards ln(1 + d) / d
fn blended(pull: u32, along: V) -> vec2<u32> {
  if (prm.separation == 0u) { return vec2<u32>(pull, 0u); }
  let length = max(norm(wide(along)).x, 1u);
  var apart = shr(mul(length, prm.unscale.x), 8u); if (all(apart == vec2<u32>(0u))) { apart = vec2<u32>(1u, 0u); }
  let ratio = div(shl(vec2<u32>(ln1p(apart), 0u), 16u), apart).x;
  let blend = shr(add(mul(ONE - prm.separation, ONE), mul(prm.separation, ratio)), 16u).x;
  return shr(mul(pull, blend), 16u);
}
fn pulled(along: i32, at: vec2<u32>, end: vec2<u32>) -> vec2<u32> {
  return within(sar(signed(mul64(vec2<u32>(u32(abs(along)), 0u), at).xy, along < 0), prm.pointPull - 8u), end);
}
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let p = placeOf(pos[i]); let c = node[i]; let r = push[i]; let mass = vec2<u32>(c.x, 0u); let s = prm.pointMass + prm.pointRepel;
    var f = change(F(${list((k) => `repelled(r[${k}], c.y, s)`)}), gravity(p, c.z));
    let end = shl(vec2<u32>(1u, 0u), min(62u - prm.degreeBits, 42u));
    for (var k = off[i]; k < off[i + 1u]; k++) {
      // From the edge's second end to its first, the lower one, as the CPU floors it
      let j = nb[k]; let first = i < j; let q = placeOf(pos[j]); let d = select(q - p, p - q, first); let at = blended(pulls[k], d);
      f = both(f, F(${list((k) => `signed(pulled(d[${k}], at, end), first)`)}));
    }
    ${each((k) => `f[${k}] = within(f[${k}], vec2<u32>(0u, 0x40000u));`)}
    let old = force[i]; force[i] = f;
    var changed = norm(change(old, f)); if (prm.fine > 0u && all(changed == vec2<u32>(0u))) { changed = vec2<u32>(1u, 0u); }
    let swinging = shrU(shlU(mul64(changed, mass), prm.fine), prm.pointMass); let twice = norm(both(old, f));
    if ((prm.flags & 2u) != 0u) { swing[i] = vec4<u32>(damped(swinging), shifted(mul64(shr(twice, 1u), vec2<u32>(prm.tractionBy, 0u)), prm.tractionShift)); }
    else { swing[i] = U(narrow(swinging), 0u, 0u); add_w4(0u, swinging); add_w4(4u, shrU(mul64(twice, mass), prm.pointMass)); }
  }
  workgroupBarrier();
  if (t == 0u) { out4(0u, SWING); out4(4u, TRACT); }
}`,

    // Fast motion's global speed and efficiency, in 128 bits
    speed: HEAD + WIDE + G(1) + /* wgsl */ `
fn least(a: U, b: U) -> U { if (lessU(b, a)) { return b; } return a; }
fn most(a: U, b: U) -> U { if (lessU(a, b)) { return b; } return a; }
@compute @workgroup_size(1) fn main() {
  if (nodes() == 0u) { return; }
  let swinging = shrU(take4(SWING), prm.fine); let twice = take4(TRACT); let traction = shrU(twice, 1u);
  let one = U(ONE, 0u, 0u, 0u); let minEff = U(3277u, 0u, 0u, 0u); let end = U(NONE, 0xffffffu, 0u, 0u);
  var eff = u(load2(EFF)); var speed = u(load2(SPEED));
  var jitter = shrU(divU(mulU(traction, prm.optimal), u(mul(prm.n, prm.n))), 16u);
  jitter = most(u(prm.optimalRoot), least(jitter, U(10u * ONE, 0u, 0u, 0u)));
  if (lessU(twice, swinging)) { if (lessU(minEff, eff)) { eff = shrU(eff, 1u); } jitter = most(jitter, one); }
  let still = all(swinging == U(0u)); var target_ = U(0u);
  if (!still) { target_ = divU(mulUU(mulU(jitter, eff.xy), traction), swinging); }
  if (lessU(mulUU(jitter, traction), shlU(swinging, 16u))) { if (lessU(minEff, eff)) { eff = shrU(mulU(eff, vec2<u32>(45875u, 0u)), 16u); } }
  else if (lessU(speed, U(0u, 1000u, 0u, 0u))) { eff = shrU(mulU(eff, vec2<u32>(85197u, 0u)), 16u); }
  let half = shrU(speed, 1u);
  if (still) { speed = addU(speed, half); }
  else if (lessU(target_, speed)) { speed = target_; }
  else { speed = addU(speed, least(subU(target_, speed), half)); }
  eff = least(eff, end); speed = least(speed, end);
  atomicStore(&g[SPEED], speed.x); atomicStore(&g[SPEED + 1u], speed.y); atomicStore(&g[EFF], eff.x); atomicStore(&g[EFF + 1u], eff.y);
}`,

    move: HEAD + WIDE + G(1) + SUMS + STRIDE + /* wgsl */ `
@group(0) @binding(5) var<storage, read> swing: array<vec2<u32>>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  if (id.x < nodes()) {
    let speed = load2(SPEED);
    let sq = mul64(speed, swing[id.x]); let root = isqrt(select(sq.yz, vec2<u32>(NONE), sq.w != 0u));
    stride(id.x, over(speed, add(vec2<u32>(ONE, 0u), shl(vec2<u32>(root, 0u), 8u))));
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, MOVED); }
}`,

    // ... with weights and smooth motion
    moveAny: HEAD + WIDE + G(1) + SUMS + STRIDE + PACE + LOG + /* wgsl */ `
@group(0) @binding(5) var<storage, read> swing: array<vec4<u32>>;
@group(0) @binding(6) var<storage, read_write> convergence: array<u32>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let s = swing[i]; var step = vec2<u32>(0u);
    if ((prm.flags & 2u) == 0u) { let speed = load2(SPEED); step = over(speed, damped(shrU(mul64(speed, s.xy), 32u))); }
    else {
      let damp = s.xy; let speed = div(shl(mul(convergence[i], ln1p(s.zw)), 16u), damp);
      // sqrt(speed f^2 / damp) = |f| sqrt(speed / damp)
      let ratio = narrow(divU(shlU(u(speed), 16u), u(damp))); let f = norm(force[i]);
      let c = shifted(mul64(narrow(shrU(mul64(f, vec2<u32>(isqrt(ratio), 0u)), 16u)), vec2<u32>(prm.convergenceBy, 0u)), prm.convergenceShift);
      convergence[i] = clamp(select(c.x, ONE, c.y != 0u), 1u, ONE);
      step = narrow(shrU(mul64(speed, prm.slow), 16u));
    }
    stride(i, shifted(u(step), -prm.lift));
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, MOVED); }
}`,

    // A spring level's whole force per node, and the energy: the sum of their squares
    spring: HEAD + WIDE + G(1) + SUMS + SUMS4 + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<S>;
@group(0) @binding(3) var<storage, read> node: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read> push: array<F>;
@group(0) @binding(5) var<storage, read> off: array<u32>;
@group(0) @binding(6) var<storage, read> nb: array<u32>;
@group(0) @binding(7) var<storage, read_write> force: array<F>;
fn pushed(x: vec2<u32>, repel: u32, from_: i32, gravity: u32) -> vec2<u32> {
  return sub(sar(mul32(x, repel), 8u), sar(signed(mul(u32(abs(from_)), gravity), from_ < 0), 24u));
}
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let p = placeOf(pos[i]); let c = node[i]; let r = push[i]; let o = p - bitcast<V>(loadN(CENTRE));
    var f = F(${list((k) => `pushed(r[${k}], c.y, o[${k}], c.z)`)});
    let end = shl(vec2<u32>(1u, 0u), min(62u - prm.degreeBits, 50u));
    for (var k = off[i]; k < off[i + 1u]; k++) {
      let d = placeOf(pos[nb[k]]) - p; let a = N(abs(d)); let length = isqrt(squares(a));
      f = both(f, F(${list((k) => `within(signed(shr(mul(a[${k}], length), 4u), d[${k}] < 0), end)`)}));
    }
    ${each((k) => `f[${k}] = within(f[${k}], vec2<u32>(0u, 0x40000u));`)}
    force[i] = f;
    var energy = U(0u);
    ${each((k) => `let a${k} = abs64(f[${k}]); energy = addU(energy, mul64(a${k}, a${k}));`)}
    add_w4(0u, energy);
  }
  workgroupBarrier();
  if (t == 0u) { out4(0u, SWING); }
}`,

    // ... each node with a force moved by the step along it, and the places summed for the next centre
    springMove: HEAD + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read_write> pos: array<S>;
@group(0) @binding(3) var<storage, read> force: array<F>;
@group(0) @binding(4) var<storage, read_write> rest: array<R>;
// The part of a step (Q16 of a position unit) along one axis, plus the rest: two's complement
fn along(way: u32, negative: bool, step: vec2<u32>, length: u32, rest: u32) -> vec2<u32> {
  return add(signed(div(mul32(step, way), vec2<u32>(length, 0u)), negative), vec2<u32>(rest, 0u));
}
// The 30 leading bits, by the largest axis's
fn lead(a: vec2<u32>, top: u32) -> u32 { if (top > 30u) { return shr(a, top - 30u).x; } return shl(a, 30u - top).x; }
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let f = force[i]; var p = placeOf(pos[i]);
    let a = F(${list((k) => `abs64(f[${k}])`)}); let top = bits64(${each((k) => `a[${k}]`, " | ")});
    if (top > 0u) {
      let way = N(${list((k) => `lead(a[${k}], top)`)});
      let length = isqrt(squares(way)); let step = load2(SPEED); var r = rest[i];
      ${each((k) => `let x${k} = along(way[${k}], minus(f[${k}]), step, length, r[${k}]); r[${k}] = x${k}.x & 0xffffu; p[${k}] += bitcast<i32>(sar(x${k}, 16u).x);`, "\n      ")}
      p = clamp(p, V(-PMAX), V(PMAX)); rest[i] = r; pos[i] = stored(p);
      add_w(0u, step);
    }
    let at = N(p + V(PMAX)); ${each((k) => `add_w(${2 + 2 * k}u, vec2<u32>(at[${k}], 0u));`, " ")}
  }
  workgroupBarrier();
  if (t == 0u) { out(0u, MOVED); ${each((k) => `out(${2 + 2 * k}u, PLACES + ${2 * k}u);`, " ")} }
}`,

    // ... the next step: longer after five better iterations in a row, shorter after a worse one; and the next centre
    cool: HEAD + WIDE + G(1) + /* wgsl */ `
@compute @workgroup_size(1) fn main() {
  if (nodes() == 0u) { return; }
  let energy = take4(SWING); let last = take4(TRACT); var by = 58982u; var better = 0u;
  if ((prm.flags & 8u) == 0u && lessU(energy, last)) {
    by = ONE; better = atomicLoad(&g[EFF]) + 1u;
    if (better >= 5u) { better = 0u; by = 72818u; }
  }
  var step = shr(mul32(load2(SPEED), by), 16u); if (step.y > 0u) { step = vec2<u32>(0u, 1u); }
  atomicStore(&g[SPEED], step.x); atomicStore(&g[SPEED + 1u], step.y); atomicStore(&g[EFF], better);
  for (var i = 0u; i < 4u; i++) { atomicStore(&g[TRACT + i], energy[i]); }
  // From Q16 of a position unit to Q16
  let moved = shr(load2(MOVED), 8u); atomicStore(&g[MOVED], moved.x); atomicStore(&g[MOVED + 1u], moved.y);
  for (var i = 0u; i < ${D}u; i++) {
    let sum = vec2<u32>(atomicExchange(&g[PLACES + 2u * i], 0u), atomicExchange(&g[PLACES + 2u * i + 1u], 0u));
    atomicStore(&g[CENTRE + i], div(sum, vec2<u32>(prm.n, 0u)).x - u32(PMAX));
  }
}`,

    length: HEAD + G(1) + SUMS + /* wgsl */ `
@group(0) @binding(2) var<storage, read> pos: array<S>;
@group(0) @binding(3) var<storage, read> off: array<u32>;
@group(0) @binding(4) var<storage, read> nb: array<u32>;
@compute @workgroup_size(${GROUP}) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) t: u32) {
  let i = id.x;
  if (i < nodes()) {
    let p = placeOf(pos[i]); var s = vec2<u32>(0u);
    for (var k = off[i]; k < off[i + 1u]; k++) { let j = nb[k]; if (j > i) { s = add(s, vec2<u32>(isqrt(squares(N(abs(placeOf(pos[j]) - p)))), 0u)); } }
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
  let settled = iteration != 1u && lessU(shlU(u(moved), 8u), mulU(u(mul(prm.tolerance, prm.n)), mean));
  if (settled) { atomicStore(&g[SETTLED], 1u); }
  if (settled || iteration + 1u >= prm.cap || !less(spent, prm.allowance)) { atomicStore(&g[DONE], 1u); }
}`,
  };
}
