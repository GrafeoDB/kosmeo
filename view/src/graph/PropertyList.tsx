import type { ReactNode } from "react";
import { useOptionalCategories } from "../colour/CategoryProvider.js";
import { pointOf, pointText } from "../location/point.js";
import { toJson } from "./json.js";

/**
 * A node's or relationship's properties, with or without the keys that start with `_`: the keys in `order` first, in
 * that order (one the item doesn't have is skipped), then the rest in the engine's order; the keys in `hidden` never
 * (also when in `order`).
 */
export function shownProperties(
  properties: Record<string, unknown>,
  hideUnderscored: boolean,
  order: readonly string[] = [],
  hidden: readonly string[] = [],
): [string, unknown][] {
  const off = new Set(hidden);
  const first = order.filter((key, i) => Object.hasOwn(properties, key) && order.indexOf(key) === i && !off.has(key));
  const listed = new Set([...first, ...off]);
  const entries: [string, unknown][] = [
    ...first.map((key): [string, unknown] => [key, properties[key]]),
    ...Object.entries(properties).filter(([key]) => !listed.has(key)),
  ];
  return hideUnderscored ? entries.filter(([key]) => !key.startsWith("_")) : entries;
}

/** A value as text: a point as its coordinates, a list as its items, comma separated (an item that is itself a list or a map as JSON), any other map as JSON. */
function show(value: unknown): string {
  if (value === null || value === undefined) return "-";
  const point = pointOf(value);
  if (point) return pointText(point);
  if (Array.isArray(value) && value.length > 0)
    return value.map((item) => (item !== null && typeof item === "object" && !pointOf(item) ? toJson(item) : show(item))).join(", ");
  return typeof value === "object" ? toJson(value) : String(value);
}

export interface PropertyListProps {
  properties: Record<string, unknown>;
  /** Leaves out the keys that start with `_`, such as `_schema` (default false). */
  hideUnderscored?: boolean;
  /** Renders a value, such as a vector; undefined falls back to the built-in text (a list comma separated, JSON for a map). */
  formatCell?(value: unknown, key: string): ReactNode | undefined;
}

/**
 * Properties as hairline rows of a mono key and a mono value, the look NodePopover and the details cards share. Each
 * key is titled with its full name, for one cut short. No properties says so. Under a CategoryProvider with
 * `propertyOrder`, its keys come first; with `hideProperties`, its keys are left out.
 */
export function PropertyList({ properties, hideUnderscored = false, formatCell }: PropertyListProps) {
  const categories = useOptionalCategories();
  const entries = shownProperties(properties, hideUnderscored, categories?.propertyOrder, categories?.hideProperties);
  if (entries.length === 0) return <p className="gu-property-empty">No properties.</p>;
  return (
    <ul className="gu-property-list">
      {entries.map(([key, value]) => (
        <li key={key}>
          <span className="gu-property-key" title={key}>
            {key}
          </span>
          <span className="gu-property-value">{formatCell?.(value, key) ?? show(value)}</span>
        </li>
      ))}
    </ul>
  );
}
