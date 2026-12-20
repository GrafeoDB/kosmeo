import { createContext, useCallback, useContext, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { categoryOf as firstLabel, displayName, relationshipName, type CaptionOf, type CategoryOf, type RelationshipCaptionOf } from "../graph/display.js";
import type { GraphData } from "../graph/data.js";
import { NODE_SHAPES } from "../graph/shapes.js";
import { propertyKeysOf, type LabelStyle, type LabelStyles } from "../style/label-style.js";
import { CategoryRegistry, countBy, type SlotChoice } from "./slots.js";

export interface CategoriesValue {
  registry: CategoryRegistry;
  /**
   * Increases when an assignment brings a new category or property key, and on each style change, so readers
   * re-render.
   */
  version: number;
  /**
   * Give the result's new categories their slots. Categories already assigned keep theirs, and a result with
   * nothing new is no change. The graph view, results and inspector call it for the result they show.
   */
  assignFrom<T extends GraphData>(result: T): void;
  /**
   * Give new categories their slots from counts the app already has (a schema list), largest first. Keep one map
   * per schema (not a new map each render), so the map can be recognised after a `scope` change.
   */
  assignCounts(counts: Map<string, number>): void;
  /** The label styles the user chose; a label without an entry has the automatic style. */
  styles: LabelStyles;
  /**
   * Change part of a label's style; it applies at once. A `slot` another label holds swaps the two, and both
   * entries are updated. An `undefined` field (and size "auto") goes back to automatic; `slot: undefined` puts the
   * label back on its automatic colour.
   */
  setStyle(category: string, patch: LabelStyle): void;
  /** Back to the automatic style: the entry is removed and the label returns to its automatic colour. */
  resetStyle(category: string): void;
  /** The property keys seen on the label's nodes in the results so far, sorted. */
  propertyKeys(category: string): string[];
  /** The style popover offers a Shape choice (the provider's `shapes`); missing is false. */
  shapes?: boolean;
  /** The category of a node, as every view under the provider reads it: the provider's `categoryOf`. */
  categoryOf: CategoryOf;
  /** A node's caption, as every view under the provider draws and reads it out: the provider's `caption`. */
  caption: CaptionOf;
  /** A relationship as the views read it out: the provider's `relationshipCaption`. */
  relationshipCaption: RelationshipCaptionOf;
  /** The property keys the cards list first, in this order: the provider's `propertyOrder`. */
  propertyOrder?: readonly string[];
  /** The property keys the cards leave out: the provider's `hideProperties`. */
  hideProperties?: readonly string[];
}

export interface CategoryProviderProps {
  /**
   * What the styles belong to, such as the open database. When it changes, the provider starts over: a fresh
   * registry and `initialStyles` as given then, without remounting anything below it. A result (in `assignFrom`) or
   * counts map (in `assignCounts`) that was first used under another scope is ignored, so what is still on screen
   * from the old database takes none of the new one's colours. The provider can only recognise objects it has seen:
   * one never used under the previous scope counts as the new scope's.
   */
  scope?: string;
  /**
   * The style popovers below offer a Shape choice (circle, square, triangle or diamond) for a label's nodes in the 2D view.
   * Default false: a style's `shape` still draws, but the popover does not offer it.
   */
  shapes?: boolean;
  /**
   * What puts a node in a category, for every view below: the graph (2D and 3D), the legend, the table's chips, the
   * style popover and the colour slots. Return a category name, or null for uncategorised (drawn in Other, as a node
   * with no label is). Default: the node's first label. Keep the function stable (outside the component or
   * memoised): a new one categorises every node again.
   */
  categoryOf?: CategoryOf;
  /**
   * A node's caption, for every view below: the graph's node labels (2D and 3D) where no style picks a caption
   * property, the popover's title, the highlight match and the keyboard read-out. Default `displayName` (the name,
   * title or label property, else the id or its IRI's local name). Keep it stable, as `categoryOf`.
   */
  caption?: CaptionOf;
  /**
   * A relationship as the views read it out, given a lookup for its ends. Default: its type and both ends by
   * `caption`, "WORKS_AT, Richard Hendricks to Pied Piper" (`relationshipName`). Keep it stable, as `categoryOf`.
   */
  relationshipCaption?: RelationshipCaptionOf;
  /**
   * The property keys the node and relationship cards list first, in this order (NodePopover's 6 rows and the details
   * cards), then the rest in the engine's order; a key an item doesn't have is skipped. Default none: the engine's order.
   */
  propertyOrder?: readonly string[];
  /**
   * The property keys the node and relationship cards leave out (NodePopover, whose "+N more" leaves them out too, and
   * the details cards), also when in `propertyOrder`. A display choice: the inspector and the data keep them.
   */
  hideProperties?: readonly string[];
  /** Styles to start from, read on mount and whenever `scope` changes. */
  initialStyles?: LabelStyles;
  /** Called with all styles after each change, for the app to keep. The package never stores them. */
  onStylesChange?(styles: LabelStyles): void;
  children?: ReactNode;
}

const CategoryContext = createContext<CategoriesValue | null>(null);

/** The entry without automatic fields; null when nothing is left. */
function cleaned(style: LabelStyle): LabelStyle | null {
  const out: LabelStyle = {};
  if (style.slot !== undefined) out.slot = style.slot;
  // Stored styles come from the app's storage: a caption is a property name, a size one of the three fixed sizes or a
  // radius in pixels, a shape one of the four
  if (typeof style.caption === "string" && style.caption !== "") out.caption = style.caption;
  if (style.size === "small" || style.size === "medium" || style.size === "large") out.size = style.size;
  // A radius in pixels, within what a node can be drawn at
  else if (typeof style.size === "number" && style.size >= 3 && style.size <= 24) out.size = style.size;
  if (style.shape && NODE_SHAPES.includes(style.shape)) out.shape = style.shape;
  return Object.keys(out).length > 0 ? out : null;
}

function withEntry(styles: LabelStyles, category: string, style: LabelStyle | null): LabelStyles {
  const next = { ...styles };
  // Defined, not assigned, so a label named __proto__ is an entry of its own instead of the object's prototype
  if (style) Object.defineProperty(next, category, { value: style, enumerable: true, writable: true, configurable: true });
  else delete next[category];
  return next;
}

/**
 * The registry with the stored slots applied, and the styles as they then stand: a slot that is no longer valid is
 * dropped (the label keeps its automatic colour), and a slot two labels claimed ends with the later one, the
 * earlier one in Other, as a swap would leave them.
 */
function start(initialStyles: LabelStyles | undefined): { registry: CategoryRegistry; styles: LabelStyles } {
  const registry = new CategoryRegistry();
  let styles: LabelStyles = {};
  for (const [category, style] of Object.entries(initialStyles ?? {})) {
    if (!style || typeof style !== "object") continue;
    let entry: LabelStyle = { ...style };
    if (entry.slot !== undefined) {
      try {
        const holder = registry.setSlot(category, entry.slot);
        if (holder !== null) styles = withEntry(styles, holder, { ...styles[holder], slot: registry.slot(holder) ?? "other" });
      } catch {
        entry = { ...entry, slot: undefined };
      }
    }
    styles = withEntry(styles, category, cleaned(entry));
  }
  return { registry, styles };
}

/**
 * Holds one registry and the label styles for the app session, so a category keeps its colour across queries and
 * a style change reaches the graph, legend, inspector and schema list together.
 */
export function CategoryProvider({
  scope,
  initialStyles,
  onStylesChange,
  shapes = false,
  categoryOf = firstLabel,
  caption = displayName,
  relationshipCaption,
  propertyOrder,
  hideProperties,
  children,
}: CategoryProviderProps) {
  // One scope's registry, the property keys seen in it and the styles it started from; a new scope replaces them all
  const [base, setBase] = useState(() => ({ scope, keys: new Map<string, Set<string>>(), ...start(initialStyles) }));
  const [version, setVersion] = useState(0);
  const [styles, setStyles] = useState<LabelStyles>(base.styles);
  if (base.scope !== scope) {
    const next = { scope, keys: new Map<string, Set<string>>(), ...start(initialStyles) };
    setBase(next);
    setStyles(next.styles);
    setVersion((v) => v + 1);
  }
  const { registry, keys } = base;
  // The scope each result or counts map was first used under: one from another scope does not seed this registry
  const scopeOf = useRef(new WeakMap<object, string | undefined>());
  const fromThisScope = useCallback(
    (source: object) => {
      if (!scopeOf.current.has(source)) scopeOf.current.set(source, scope);
      return scopeOf.current.get(source) === scope;
    },
    [scope],
  );
  const current = useRef(styles);
  useLayoutEffect(() => {
    current.current = base.styles;
  }, [base]);
  const changed = useRef(onStylesChange);
  useLayoutEffect(() => {
    changed.current = onStylesChange;
  }, [onStylesChange]);

  const assignFrom = useCallback(
    (result: GraphData) => {
      if (!fromThisScope(result)) return;
      // Count each node once, however many rows repeat it
      const unique = new Map(result.nodes.map((n) => [n.id, n]));
      const counts = countBy(unique.values(), (n) => categoryOf(n) ?? undefined);
      let changed = registry.assign(counts);
      for (const category of counts.keys()) {
        const seen = keys.get(category) ?? new Set<string>();
        for (const key of propertyKeysOf(result, category, categoryOf)) {
          if (seen.has(key)) continue;
          seen.add(key);
          changed = true;
        }
        keys.set(category, seen);
      }
      // Several parts assign from the same result; only a new category or property key is a change
      if (changed) setVersion((v) => v + 1);
    },
    [registry, keys, fromThisScope, categoryOf],
  );

  const assignCounts = useCallback(
    (counts: Map<string, number>) => {
      if (!fromThisScope(counts)) return;
      // Only a new category is a change, so a list that renders again does not loop
      if (registry.assign(counts)) setVersion((v) => v + 1);
    },
    [registry, fromThisScope],
  );

  const commit = useCallback((next: LabelStyles) => {
    current.current = next;
    setStyles(next);
    setVersion((v) => v + 1);
    changed.current?.(next);
  }, []);

  /**
   * After a swap, the label that moved along keeps its new slot as its own choice; back on its automatic slot, it
   * has no slot entry left.
   */
  const movedAlong = useCallback(
    (next: LabelStyles, holder: string | null): LabelStyles => {
      if (holder === null) return next;
      const slot: SlotChoice = registry.slot(holder) ?? "other";
      const own = slot === registry.automatic(holder) ? undefined : slot;
      return withEntry(next, holder, cleaned({ ...next[holder], slot: own }));
    },
    [registry],
  );

  const setStyle = useCallback(
    (category: string, patch: LabelStyle) => {
      let holder: string | null = null;
      if ("slot" in patch) holder = patch.slot === undefined ? registry.reset(category) : registry.setSlot(category, patch.slot);
      const entry = cleaned({ ...current.current[category], ...patch });
      commit(movedAlong(withEntry(current.current, category, entry), holder));
    },
    [registry, commit, movedAlong],
  );

  const resetStyle = useCallback(
    (category: string) => {
      const holder = registry.reset(category);
      commit(movedAlong(withEntry(current.current, category, null), holder));
    },
    [registry, commit, movedAlong],
  );

  const propertyKeys = useCallback((category: string) => [...(keys.get(category) ?? [])].sort(), [keys]);

  const relationshipOf = useMemo<RelationshipCaptionOf>(
    () => relationshipCaption ?? ((edge, nodeOf) => relationshipName(edge, nodeOf, caption)),
    [relationshipCaption, caption],
  );
  const value = useMemo<CategoriesValue>(
    () => ({
      registry,
      version,
      assignFrom,
      assignCounts,
      styles,
      setStyle,
      resetStyle,
      propertyKeys,
      shapes,
      categoryOf,
      caption,
      relationshipCaption: relationshipOf,
      propertyOrder,
      hideProperties,
    }),
    [
      registry,
      version,
      assignFrom,
      assignCounts,
      styles,
      setStyle,
      resetStyle,
      propertyKeys,
      shapes,
      categoryOf,
      caption,
      relationshipOf,
      propertyOrder,
      hideProperties,
    ],
  );
  return <CategoryContext.Provider value={value}>{children}</CategoryContext.Provider>;
}

export function useCategories(): CategoriesValue {
  const value = useContext(CategoryContext);
  if (!value) throw new Error("useCategories needs a CategoryProvider above it");
  return value;
}

/**
 * The categories the views colour by when a `CategoryProvider` is above, else null: for an app's own parts (a results
 * table, a chip) that also render without a provider, where `useCategories` would throw.
 */
export function useOptionalCategories(): CategoriesValue | null {
  return useContext(CategoryContext);
}

/**
 * Feeds the categories of the result an app's own part shows (a results table, an inspector) into the provider the
 * views read, before the part paints, so its chips have their colours even when no graph view is mounted. Does
 * nothing without a provider or a result.
 */
export function useAssignFrom(result: GraphData | null | undefined): void {
  const assignFrom = useContext(CategoryContext)?.assignFrom;
  useLayoutEffect(() => {
    if (result && assignFrom) assignFrom(result);
  }, [result, assignFrom]);
}
