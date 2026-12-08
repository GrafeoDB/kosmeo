/**
 * PCA by power iteration: project high-dimensional vectors (embeddings) to 3D, for the 3D view's vector space.
 * Deterministic and dependency-free. The covariance is never built: each iteration multiplies through the centred
 * data, so a step costs points times dimensions (a few milliseconds for hundreds of 1,536-dimensional vectors). The
 * axes are fitted on an even sample of at most 2,000 vectors, so a large set costs no more to fit than that; every
 * vector is then projected.
 */

/** The most vectors the axes are fitted on. */
const SAMPLE_MAX = 2000;
/** Power iteration stops once the unit vector moves less than this (squared): about 1e-6 per step. */
const TOLERANCE = 1e-12;

function dot(a: Float64Array, b: Float64Array): number {
  let s = 0;
  for (let i = 0; i < a.length; i++) s += a[i] * b[i];
  return s;
}

function normalize(v: Float64Array): number {
  const n = Math.sqrt(dot(v, v));
  if (n > 0) for (let i = 0; i < v.length; i++) v[i] /= n;
  return n;
}

/** Remove the parts of `v` along the components found before, so the iteration finds the next one. */
function orthogonalize(v: Float64Array, components: Float64Array[]): void {
  for (const c of components) {
    const d = dot(v, c);
    for (let i = 0; i < v.length; i++) v[i] -= d * c[i];
  }
}

// Deterministic starts: nearly all ones, so no axis starts orthogonal to it; then an irregular one, for data whose
// spread happens to lie at right angles to the first
const STARTS = [(i: number) => 1 + (i % 7) * 0.01, (i: number) => Math.sin(i * 12.9898 + 78.233)];

/** The largest eigenvector of the centred data's covariance outside `components`, and its eigenvalue. */
function topComponent(centred: Float64Array[], dims: number, components: Float64Array[]): { vec: Float64Array; value: number } {
  let best: { vec: Float64Array; value: number } = { vec: new Float64Array(dims), value: 0 };
  for (const start of STARTS) {
    const found = iterate(centred, dims, components, start);
    if (found.value > best.value) best = found;
    // A start that found spread converges to the largest component; the next is only for one that found none
    if (best.value > 0) break;
  }
  return best;
}

/** Power iteration from one start. */
function iterate(centred: Float64Array[], dims: number, components: Float64Array[], start: (i: number) => number): { vec: Float64Array; value: number } {
  const n = centred.length;
  let v = new Float64Array(dims);
  for (let i = 0; i < dims; i++) v[i] = start(i);
  orthogonalize(v, components);
  normalize(v);
  let value = 0;
  for (let iter = 0; iter < 1000; iter++) {
    // Covariance times v, through the data: sum of c (c . v) / (n - 1)
    const next = new Float64Array(dims);
    for (const c of centred) {
      const s = dot(c, v);
      for (let i = 0; i < dims; i++) next[i] += c[i] * s;
    }
    for (let i = 0; i < dims; i++) next[i] /= Math.max(n - 1, 1);
    orthogonalize(next, components);
    value = normalize(next);
    if (value === 0) return { vec: next, value };
    let change = 0;
    for (let i = 0; i < dims; i++) change += (next[i] - v[i]) ** 2;
    v = next;
    if (change < TOLERANCE) break;
  }
  return { vec: v, value };
}

/**
 * The mean of all vectors and up to three directions of largest spread, largest first, fitted on an even sample of
 * at most `limit` vectors (evenly spaced, so the same set gives the same axes). A vector with a NaN or an infinity
 * spoils the mean, and every vector then projects to zeros. Exported for its tests.
 */
export function principalAxes(vectors: number[][], limit = SAMPLE_MAX): { mean: Float64Array; axes: Float64Array[]; sample: number } {
  const n = vectors.length;
  // A loop, not Math.max(...): spreading hundreds of thousands of arguments overflows the stack
  let dims = 0;
  for (const v of vectors) if (v.length > dims) dims = v.length;
  const mean = new Float64Array(dims);
  for (const v of vectors) for (let i = 0; i < v.length; i++) mean[i] += v[i] / n;
  // Evenly spaced through the set, exactly min(n, limit) of them
  const count = Math.min(n, limit);
  const centred: Float64Array[] = [];
  for (let i = 0; i < count; i++) centred.push(centre(vectors[Math.floor((i * n) / count)], mean));

  const axes: Float64Array[] = [];
  let first = 0;
  for (let k = 0; k < Math.min(3, dims); k++) {
    const { vec, value } = topComponent(centred, dims, axes);
    // No spread left (rounding noise only): this axis and the ones after it stay zero
    if (value === 0 || value <= first * 1e-12) break;
    if (k === 0) first = value;
    axes.push(vec);
  }
  return { mean, axes, sample: centred.length };
}

function centre(v: number[], mean: Float64Array): Float64Array {
  const c = new Float64Array(mean.length);
  for (let i = 0; i < mean.length; i++) c[i] = (v[i] ?? 0) - mean[i];
  return c;
}

/**
 * The vectors projected onto their three directions of largest spread, largest first, centred on their mean. Fewer
 * than three points or dimensions give zeros on the axes without spread; an empty vector counts as all zeros.
 */
export function pca3(vectors: number[][]): [number, number, number][] {
  if (vectors.length === 0) return [];
  const { mean, axes } = principalAxes(vectors);
  return vectors.map((v) => {
    const c = centre(v, mean);
    return [0, 1, 2].map((k) => (axes[k] ? dot(c, axes[k]) : 0)) as [number, number, number];
  });
}
