import { createContext, useCallback, useContext, useLayoutEffect, useMemo, useState, type ReactNode } from "react";
import { DARK, LIGHT } from "./palette.js";
import { DEFAULT_STORAGE_KEY, readStoredTheme, storeTheme } from "./theme-store.js";
import type { Palette, Theme } from "./types.js";

export interface ThemeContextValue {
  theme: Theme;
  setTheme(theme: Theme): void;
  toggle(): void;
  palette: Palette;
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

export interface ThemeProviderProps {
  /** The theme when none is stored. Default "dark". */
  defaultTheme?: Theme;
  /** The localStorage key. Default "kosmeo-view-theme". */
  storageKey?: string;
  /**
   * The colours of each theme: the 8 category colours, Other and the graph's own. Default the views' palette
   * (`LIGHT` and `DARK`). Keep the object stable: a new one repaints every view below.
   */
  palettes?: { light: Palette; dark: Palette };
  children?: ReactNode;
}

const VIEW_PALETTES = { light: LIGHT, dark: DARK };

export function ThemeProvider({ defaultTheme = "dark", storageKey = DEFAULT_STORAGE_KEY, palettes = VIEW_PALETTES, children }: ThemeProviderProps) {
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

  const value = useMemo<ThemeContextValue>(
    () => ({ theme, setTheme, toggle, palette: theme === "dark" ? palettes.dark : palettes.light }),
    [theme, setTheme, toggle, palettes],
  );
  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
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
const BARE_THEME: ThemeContextValue = { theme: "dark", setTheme: NO_CHANGE, toggle: NO_CHANGE, palette: DARK };

/**
 * The views' theme where the page has no ThemeProvider: the dark default, without writing `data-theme` on the page or
 * anything to storage. Under a ThemeProvider it adds nothing.
 */
export function BareTheme({ children }: { children?: ReactNode }) {
  const outer = useContext(ThemeContext);
  return outer ? children : <ThemeContext.Provider value={BARE_THEME}>{children}</ThemeContext.Provider>;
}
