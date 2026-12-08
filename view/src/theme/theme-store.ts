import type { Theme } from "./types.js";

export const DEFAULT_STORAGE_KEY = "kosmeo-view-theme";

/** The stored theme, or `fallback` (dark) when nothing valid is stored or storage is blocked. */
export function readStoredTheme(key: string = DEFAULT_STORAGE_KEY, fallback: Theme = "dark"): Theme {
  try {
    const value = localStorage.getItem(key);
    return value === "light" || value === "dark" ? value : fallback;
  } catch {
    return fallback;
  }
}

/** Stores the theme. A blocked or full storage is ignored: the theme still holds for the session. */
export function storeTheme(theme: Theme, key: string = DEFAULT_STORAGE_KEY): void {
  try {
    localStorage.setItem(key, theme);
  } catch {
    // Storage is unavailable; nothing to do
  }
}
