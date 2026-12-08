// The last press on a graph's stage, for a card that opens from it: a press there moves no focus (by design), so the
// element focused before it is not where the card came from

let pressed: Element | null = null;
let watchers = 0;

// Only a press on the stage itself, where Sigma draws: the tools, the legend and the zoom buttons take focus
const onPress = (event: Event) => {
  pressed = event.target instanceof Element && event.target.closest(".gu-graph-stage") ? event.target : null;
};
// A key or a focus move after it: the press is no longer the user's last input, whenever the card opens
const forget = () => void (pressed = null);

/**
 * Watches presses while a graph view is mounted: the first one adds the listeners, the last one to go removes them
 * and drops the press it kept. Returns the function that ends this watch.
 */
export function watchPresses(): () => void {
  if (typeof document === "undefined") return () => {};
  if (watchers++ === 0) {
    document.addEventListener("pointerdown", onPress, { capture: true });
    document.addEventListener("keydown", forget, { capture: true });
    document.addEventListener("focusin", forget, { capture: true });
  }
  let ended = false;
  return () => {
    if (ended) return;
    ended = true;
    if (--watchers > 0) return;
    document.removeEventListener("pointerdown", onPress, { capture: true });
    document.removeEventListener("keydown", forget, { capture: true });
    document.removeEventListener("focusin", forget, { capture: true });
    pressed = null;
  };
}

/** The focus target of the graph whose stage was the user's last input, or null. */
export function pressedGraph(): HTMLElement | null {
  if (pressed === null || !pressed.isConnected) return null;
  return pressed.closest(".gu-graph")?.querySelector<HTMLElement>(".gu-graph-focus") ?? null;
}
