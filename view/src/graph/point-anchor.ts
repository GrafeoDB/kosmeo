/** How far a popup opened at a point keeps from the window's edges, in pixels. */
export const EDGE = 8;

const inside = (at: number, size: number) => Math.min(Math.max(at, EDGE), Math.max(EDGE, size - EDGE));

/**
 * A popup's anchor at a point in the window, held EDGE inside its edges. A popup shifts only while it still touches
 * its anchor, so one opened at the very edge could not shift in.
 */
export function pointAnchor(x: number, y: number): { getBoundingClientRect(): DOMRect } {
  return { getBoundingClientRect: () => new DOMRect(inside(x, window.innerWidth), inside(y, window.innerHeight), 0, 0) };
}
