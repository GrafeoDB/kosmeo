import { useMemo, type CSSProperties } from "react";
import { PRESETS } from "../presets/index.js";
import { resolvePreset } from "../presets/resolve.js";
import type { CustomPreset, ViewPreset } from "../presets/types.js";
import { viewNotes, type ViewNotes } from "../graph/texts.js";
import { Select } from "../page/Select.js";
import { useOptionalTheme } from "./ThemeProvider.js";

export interface PresetPickerProps {
  /** The chosen preset's name: one of the kit's (`PRESETS`) or a key of `presets`. Give `ThemeProvider` the same. */
  value: string;
  /** A preset was picked: its name. */
  onChange(name: string): void;
  /** An app's own presets by name, listed after the kit's five; one of the kit's names here replaces the kit's preset. */
  presets?: Record<string, ViewPreset | CustomPreset>;
  /** The kit's texts the picker reads (`presetLabel` and `presetName`); each one left out keeps the default (`VIEW_NOTES`). */
  notes?: Partial<ViewNotes>;
  /** `sm` is the 24px trigger, for a toolbar; the default is the 28px control. */
  size?: "md" | "sm";
  className?: string;
}

/**
 * A labelled list of the kit's presets and an app's own, each named and shown by its 8 category colours (in its shapes,
 * for `print`) on the theme now showing. Controlled: the app keeps the name and passes it to `ThemeProvider`'s
 * `preset` too; the kit never shows it on its own. Built on UI SDK's select, so the keyboard works as a native one's.
 */
export function PresetPicker({ value, onChange, presets, notes, size, className }: PresetPickerProps) {
  const texts = useMemo(() => viewNotes(notes), [notes]);
  const theme = useOptionalTheme()?.theme ?? "dark";
  const resolved = useMemo(() => Object.entries({ ...PRESETS, ...presets }).map(([name, preset]) => ({ name, preset: resolvePreset(preset) })), [presets]);
  const options = resolved.map(({ name, preset }) => ({
    value: name,
    label: texts.presetName(name),
    icon: (
      <span className="gu-preset-swatches">
        {preset[theme].data.map((colour, slot) => {
          const shape = preset.shapes?.[slot];
          return (
            <span
              key={slot}
              className="gu-swatch"
              data-shape={shape && shape !== "circle" ? shape : undefined}
              style={{ "--gu-swatch": colour } as CSSProperties}
            />
          );
        })}
      </span>
    ),
  }));
  return (
    <Select
      label={texts.presetLabel}
      options={options}
      value={options.some((o) => o.value === value) ? value : null}
      onChange={onChange}
      size={size}
      className={className ? `gu-preset-picker ${className}` : "gu-preset-picker"}
    />
  );
}
