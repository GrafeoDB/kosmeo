/** Camera moves from the zoom controls, in milliseconds; zero under reduced motion. */
export const ZOOM_DURATION = 200;

export function prefersReducedMotion(): boolean {
  return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}
