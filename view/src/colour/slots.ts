import type { Palette } from "../theme/types.js";

// The eight data colours go to the largest categories by count (ties by name); every other category is "Other".
// A category keeps its slot for the life of the registry: later results and reruns never repaint it, and a slot
// whose category disappears is not handed out again. Colours are looked up by slot, so a theme switch shows the
// same slot in the other theme colour. A user choice (setSlot) can move a category to any slot or to Other;
// automatic assignment never takes a slot that was handed out before, by either route. A reset of a category it never
// placed (one styled from storage) does once none is left, so it lands on Other only while all eight are held. A
// category that went to Other stays there for the life of the registry, even when a later result would have room
// for it: its colour must not change between queries. Only a user choice moves it out.

export const SLOTS = 8;

/** The category of each slot is unique; "other" is the Other category. */
export type SlotChoice = number | "other";

export class CategoryRegistry {
  private slots = new Map<string, number>();
  private other = new Set<string>();
  /** Every slot handed out so far, automatically or by choice. */
  private given = new Set<number>();
  /** What automatic assignment gave each category first, for reset. */
  private auto = new Map<string, SlotChoice>();

  /**
   * Give the largest new categories the free slots, in descending count (ties by name); the rest become Other.
   * Returns whether any category was new.
   */
  assign(counts: Map<string, number>): boolean {
    const fresh = [...counts.entries()]
      .filter(([category]) => !this.slots.has(category) && !this.other.has(category))
      .sort(([a, ca], [b, cb]) => cb - ca || (a < b ? -1 : a > b ? 1 : 0));
    for (const [category] of fresh) this.place(category);
    return fresh.length > 0;
  }

  /** The lowest slot never handed out, or Other when all eight were; `reuse` then takes the lowest slot nobody holds. */
  private place(category: string, reuse = false): void {
    let slot = 0;
    while (slot < SLOTS && this.given.has(slot)) slot++;
    if (slot === SLOTS && reuse) {
      slot = 0;
      while (slot < SLOTS && this.holder(slot) !== null) slot++;
    }
    if (slot < SLOTS) {
      this.slots.set(category, slot);
      this.given.add(slot);
      this.auto.set(category, slot);
    } else {
      this.other.add(category);
      this.auto.set(category, "other");
    }
  }

  /** The category slot (0 to 7), or null for Other and for a category never assigned. */
  slot(category: string): number | null {
    return this.slots.get(category) ?? null;
  }

  /** What automatic assignment gave the category (a slot or "other"), or null when it never placed it. */
  automatic(category: string): SlotChoice | null {
    return this.auto.get(category) ?? null;
  }

  /** The category that holds a slot, if any. */
  holder(slot: number): string | null {
    for (const [category, s] of this.slots) if (s === slot) return category;
    return null;
  }

  /**
   * A user choice: move the category to a slot or to Other. Picking a slot another category holds swaps the two
   * (the holder takes this category's slot, or Other when it had none). Other frees the slot; only another choice
   * hands it out again. Returns the category that moved along, if any.
   */
  setSlot(category: string, slot: SlotChoice): string | null {
    if (slot !== "other" && !(Number.isInteger(slot) && slot >= 0 && slot < SLOTS)) {
      throw new RangeError(`A slot is 0 to ${SLOTS - 1} or "other", not ${String(slot)}`);
    }
    const current = this.slot(category);
    if (slot === "other") {
      this.slots.delete(category);
      this.other.add(category);
      return null;
    }
    if (current === slot) return null;
    const holder = this.holder(slot);
    if (holder !== null) {
      if (current === null) {
        this.slots.delete(holder);
        this.other.add(holder);
      } else {
        this.slots.set(holder, current);
      }
    }
    this.slots.set(category, slot);
    this.other.delete(category);
    this.given.add(slot);
    return holder;
  }

  /**
   * Back to the automatic choice: the slot automatic assignment gave the category (swapping with its holder now),
   * or Other when it gave Other. A category the registry never placed itself is placed now, as a new one would be, or
   * on the lowest free slot when every slot was handed out before.
   * Returns the category that moved along, if any.
   */
  reset(category: string): string | null {
    const auto = this.auto.get(category);
    if (auto !== undefined) return this.setSlot(category, auto);
    this.slots.delete(category);
    this.other.delete(category);
    this.place(category, true);
    return null;
  }

  /** The category colour in a theme: its slot data colour, else Other. Null is Other. */
  colorFor(category: string | null, palette: Palette): string {
    const slot = category === null ? null : this.slot(category);
    return slot === null ? palette.other : palette.data[slot];
  }
}

/** How often each key occurs, in first-seen order; items without a key are skipped. */
export function countBy<T>(items: Iterable<T>, key: (item: T) => string | undefined): Map<string, number> {
  const counts = new Map<string, number>();
  for (const item of items) {
    const k = key(item);
    if (k !== undefined) counts.set(k, (counts.get(k) ?? 0) + 1);
  }
  return counts;
}
