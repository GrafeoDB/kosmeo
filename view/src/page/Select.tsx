import {
  Select as SdkSelect,
  SelectContent,
  SelectItem,
  SelectItemIcon,
  SelectItemIndicator,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from "@ui-sdk/react/select";
import type { ButtonHTMLAttributes, ReactNode } from "react";
import { useOptionalTheme } from "../theme/ThemeProvider.js";

/** One choice of a `Select`. */
export interface SelectOption {
  value: string;
  /** Its name: the text the trigger shows, a screen reader reads and typeahead matches. */
  label: string;
  /** A muted line under the name in the list, such as a gloss; the trigger shows the name only, and typeahead matches the name. */
  detail?: string;
  /** Drawn before the name, in the list and on the trigger, and left out of its name (UI SDK's item icon). */
  icon?: ReactNode;
}

/** Set on the trigger: `id`, `aria-invalid` and `aria-describedby` for a form's own checks, `aria-label` where no label shows. */
type TriggerProps = Pick<ButtonHTMLAttributes<HTMLButtonElement>, "id" | "aria-label" | "aria-invalid" | "aria-describedby" | "autoFocus">;

export interface SelectProps extends TriggerProps {
  /**
   * The visible label, which names the trigger; pressing it focuses the trigger. Leave it out inside a UI SDK `Field`,
   * whose label names the trigger (its description and error describe it, its `invalid` marks it), or give `aria-label`.
   */
  label?: ReactNode;
  options: readonly SelectOption[];
  /** The chosen option's value; null shows `placeholder`. */
  value: string | null;
  onChange(value: string): void;
  placeholder?: string;
  /** Can't be focused, opened or changed, as a disabled native select. */
  disabled?: boolean;
  /** `sm` is the 24px trigger; the default is the 28px control, as `Button`'s. */
  size?: "md" | "sm";
  className?: string;
}

/**
 * UI SDK's select in the package's look: a visible label, a trigger with the control radius, and a list in the menu's
 * look (in the body, below the trigger and at least its width, 8px from the window edges), each option with an icon
 * beside its name, its detail under it, and a check on the chosen one. The keys are UI SDK's: Enter, Space or the
 * arrows open it, the arrows, Home, End and typing move, Enter picks and Escape closes.
 */
export function Select({ label, options, value, onChange, placeholder, disabled, size = "md", className, ...trigger }: SelectProps) {
  const chosen = options.find((o) => o.value === value);
  // The list is in the body, away from the kit's root: it carries the preset's tokens itself, as a sheet does
  const tokens = useOptionalTheme()?.tokens;
  return (
    <SdkSelect
      value={value}
      onValueChange={(next) => {
        if (typeof next === "string") onChange(next);
      }}
      items={options.map(({ value, label }) => ({ value, label }))}
      placeholder={placeholder}
      disabled={disabled}
    >
      <div className={className ? `gu-select ${className}` : "gu-select"}>
        {label != null ? <SelectLabel className="gu-select-label">{label}</SelectLabel> : null}
        <SelectTrigger {...trigger} className={size === "sm" ? "gu-select-trigger gu-select-sm" : "gu-select-trigger"}>
          {/* The chosen option's icon, drawn here as it is in the list: the list's own copy waits for a first opening */}
          {chosen?.icon ? (
            <span className="gu-select-icon" aria-hidden="true">
              {chosen.icon}
            </span>
          ) : null}
          <SelectValue className="gu-select-value" />
          <svg className="gu-select-chevron" viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
            <path d="M4 6l4 4 4-4" />
          </svg>
        </SelectTrigger>
      </div>
      <SelectContent
        className="gu-root gu-select-list"
        side="bottom"
        align="start"
        sideOffset={4}
        collisionPadding={8}
        container={typeof document === "undefined" ? undefined : document.body}
        style={tokens}
      >
        {options.map((option) => (
          // Named by its text, the detail included, which voice control and axe's label-in-name rule read as its label;
          // the trigger and typeahead take `label` alone
          <SelectItem key={option.value} value={option.value} label={option.label} className="gu-select-item">
            {option.icon ? <SelectItemIcon className="gu-select-icon">{option.icon}</SelectItemIcon> : null}
            {option.detail ? (
              <span className="gu-select-item-text">
                <span className="gu-select-item-name">{option.label}</span> <span className="gu-select-item-detail">{option.detail}</span>
              </span>
            ) : (
              option.label
            )}
            <SelectItemIndicator className="gu-select-check">
              <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="1.75" aria-hidden="true">
                <path d="M3.5 8.5l3 3 6-7" />
              </svg>
            </SelectItemIndicator>
          </SelectItem>
        ))}
      </SelectContent>
    </SdkSelect>
  );
}
