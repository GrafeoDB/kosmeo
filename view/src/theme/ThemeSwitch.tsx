import { Tooltip } from "../page/Tooltip.js";
import { useTheme } from "./ThemeProvider.js";

/** A 30px icon button that switches between the dark and the light theme. */
export function ThemeSwitch() {
  const { theme, toggle } = useTheme();
  const label = theme === "dark" ? "Switch to light theme" : "Switch to dark theme";
  return (
    <Tooltip content={label} side="bottom" type="label">
      <button type="button" className="gu-theme-switch" aria-label={label} onClick={toggle}>
        <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" aria-hidden="true">
          {theme === "dark" ? (
            <>
              <circle cx="8" cy="8" r="3" />
              <path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M12.6 3.4l-1 1M4.4 11.6l-1 1" />
            </>
          ) : (
            <path d="M13.5 9.6A5.5 5.5 0 0 1 6.4 2.5a5.5 5.5 0 1 0 7.1 7.1z" />
          )}
        </svg>
      </button>
    </Tooltip>
  );
}
