import type { ReactNode } from "react";

/**
 * Whether a slot has content to show: `0` and `"0"` do, while `undefined`, `null`, a boolean and `""` do not, as
 * `open && <Part />` or `count && "…"` give them.
 */
export const isSlotContent = (node: ReactNode): boolean => node !== undefined && node !== null && typeof node !== "boolean" && node !== "";
