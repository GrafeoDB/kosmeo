import type { LayoutRan } from "./engine-run.js";
import type { ViewNotes } from "./texts.js";

// About as wide as a real one, so the camera fits clear of it before the run is done
const ROOM: LayoutRan = { preset: "kosmeo", device: "gpu", deviceReason: "", cut: false, ms: 999 };

/** How the layout ran, at the stage's foot; until one has, its room is kept, unseen. */
export function Meter({ run, text }: { run: LayoutRan | null; text: ViewNotes["meter"] }) {
  return (
    <p className="gu-float gu-graph-meter" data-waiting={run === null || undefined}>
      {text(run ?? ROOM)}
    </p>
  );
}
