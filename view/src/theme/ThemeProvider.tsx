import { createContext, useCallback, useContext, useLayoutEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { PRESETS } from "../presets/index.js";
import { cssVariables, resolvePreset } from "../presets/resolve.js";
import type { CustomPreset, NodeShape, ViewPreset } from "../presets/types.js";
import { DARK, paletteOf } from "./palette.js";
import { DEFAULT_STORAGE_KEY, readStoredTheme, storeTheme } from "./theme-store.js";
import type { Palette, Theme } from "./types.js";

export interface ThemeContextValue {
  theme: Theme;
  setTheme(theme: Theme): void;
  toggle(): void;
  palette: Palette;
  /** The preset's colour tokens for this theme, as custom properties: set on the kit's root, and on a part rendered away from it (a sheet). */
  tokens: CSSProperties;
  /** The preset's shape per category slot, below a label style's (`print` sets them); none draws circles. */
  shapes?: readonly NodeShape[];
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

export interface ThemeProviderProps {
  /** The theme when none is stored. Default "dark". */
  defaultTheme?: Theme;
  /** The localStorage key. Default "kosmeo-view-theme". */
  storageKey?: string;
  /**
   * The colours of the kit below, both themes: a preset's name (`"kosmeo"`, the default, `"neutral"`,
   * `"high-contrast"`, `"colour-blind"` or `"print"`), or a preset object, an app's own resolved over kosmeo's
   * (`resolvePreset`). The canvases draw with its palette and the kit's DOM reads its tokens, set as custom
   * properties on the kit's root, so the two always agree; the page's own CSS is left alone. Keep an object stable: a
   * new one repaints every view below.
   */
  preset?: keyof typeof PRESETS | ViewPreset | CustomPreset;
  children?: ReactNode;
}

export function ThemeProvider({ defaultTheme = "dark", storageKey = DEFAULT_STORAGE_KEY, preset = "kosmeo", children }: ThemeProviderProps) {
  const resolved = useMemo(() => resolvePreset(typeof preset === "string" ? PRESETS[preset] : preset), [preset]);
  const [theme, setThemeState] = useState<Theme>(() => readStoredTheme(storageKey, defaultTheme));
  // Another key is another stored choice: read it when the key changes
  const [key, setKey] = useState(storageKey);
  if (key !== storageKey) {
    setKey(storageKey);
    setThemeState(readStoredTheme(storageKey, defaultTheme));
  }

  // A layout effect, so the first paint already has the theme
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  const setTheme = useCallback(
    (next: Theme) => {
      setThemeState(next);
      storeTheme(next, storageKey);
    },
    [storageKey],
  );
  const toggle = useCallback(() => setTheme(theme === "dark" ? "light" : "dark"), [theme, setTheme]);

  const value = useMemo<ThemeContextValue>(() => {
    const side = theme === "dark" ? resolved.dark : resolved.light;
    return { theme, setTheme, toggle, palette: paletteOf(side), tokens: cssVariables(side, "gu") as CSSProperties, shapes: resolved.shapes };
  }, [theme, setTheme, toggle, resolved]);
  // The kit's root: the preset's tokens for the kit's DOM, a box of its own only for them (display: contents)
  return (
    <ThemeContext.Provider value={value}>
      <div className="gu-theme" data-preset={resolved.name} style={value.tokens}>
        {children}
      </div>
    </ThemeContext.Provider>
  );
}

export function useTheme(): ThemeContextValue {
  const value = useContext(ThemeContext);
  if (!value) throw new Error("useTheme needs a ThemeProvider above it");
  return value;
}

/**
 * The theme, or null without a ThemeProvider above (for parts that work without one); under `BareTheme` alone, the dark
 * default it gives. Not exported from the package.
 */
export function useOptionalTheme(): ThemeContextValue | null {
  return useContext(ThemeContext);
}

const NO_CHANGE = () => {};
/** The theme a view uses without a ThemeProvider: dark, as the stylesheet's `:root` is, and nothing to switch or store. */
const BARE_THEME: ThemeContextValue = { theme: "dark", setTheme: NO_CHANGE, toggle: NO_CHANGE, palette: DARK, tokens: {} };

/**
 * The views' theme where the page has no ThemeProvider: the dark default, without writing `data-theme` on the page or
 * anything to storage. Under a ThemeProvider it adds nothing.
 */
export function BareTheme({ children }: { children?: ReactNode }) {
  const outer = useContext(ThemeContext);
  return outer ? children : <ThemeContext.Provider value={BARE_THEME}>{children}</ThemeContext.Provider>;
}
