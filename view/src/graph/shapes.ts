/** A node's outline in the 2D view: a label's style picks it, and a missing one is a circle. */
export type NodeShape = "circle" | "square" | "diamond";

export const NODE_SHAPES: readonly NodeShape[] = ["circle", "square", "diamond"];

/**
 * The size Sigma draws a node of `size` at. A diamond is the square of its size turned 45 degrees, so a square and a
 * diamond of one size are the same square: Sigma's diamond reaches its drawn size at the tips, its square at the
 * sides, so the diamond is drawn at size times the root of 2.
 */
export function drawnSize(shape: NodeShape, size: number): number {
  return shape === "diamond" ? size * Math.SQRT2 : size;
}

/** In a framed box, a node's ring in box units, as the home page strokes it (site.css: 1.5, lit 2.2). */
export const FRAMED_RING = 1.5;
export const FRAMED_LIT_RING = 2.2;
/**
 * There, the gap between a node as drawn and its caption: the home page puts a caption 4 units past r, which is 3.25
 * past a circle's or square's ring centred on r (framedSize).
 */
export const FRAMED_GAP = 4 - FRAMED_RING / 2;

/**
 * The size a node is drawn at in a framed box, with a ring `ring` units wide: the home page's stroke is centred on the
 * shape's edge, half of it outside, and Sigma's ring is drawn inside the node, so a circle or square is drawn half a
 * ring larger (its fill then ends half a ring inside, as the home page's does). A diamond stays as it is: the home
 * page rounds its tips by 2, which takes back about what the stroke adds, so its tips already end where Sigma's do.
 */
export function framedSize(shape: NodeShape, drawn: number, ring: number): number {
  return shape === "diamond" ? drawn : drawn + ring / 2;
}

/** The size a style gave, from the size a node is drawn at: what the 3D view draws its sphere at. */
export function styleSize(shape: NodeShape, drawn: number): number {
  return shape === "diamond" ? drawn / Math.SQRT2 : drawn;
}
