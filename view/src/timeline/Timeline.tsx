import { Slider, SliderControl, SliderThumb, SliderTrack } from "@ui-sdk/react/slider";
import { useEffect, useEffectEvent, useMemo, useRef, useState, type CSSProperties } from "react";
import { graphData, type EdgeInput, type GraphEdge, type GraphNode, type NodeInput } from "../graph/data.js";
import type { GraphShown } from "../graph/shown.js";
import { Button } from "../page/Button.js";
import { autoProperty, binName, binOf, binsOf, timeOfValue } from "./time.js";

// How long play stays on each step
const STEP_MS = 700;

export interface TimelineProps {
  /** The loaded graph's nodes, as the view takes them. */
  nodes: readonly NodeInput[];
  edges?: readonly EdgeInput[];
  /**
   * The date property, by name, or "auto" (default): the one property whose non-null values are at least 90% Dates or
   * strict ISO 8601 strings, over nodes and edges. A named property also reads numbers, as epoch milliseconds.
   */
  property?: string;
  /** Reads an item's time instead, in epoch milliseconds, or null for an undated item; `property` is then not read. */
  timeOf?(item: GraphNode | GraphEdge): number | null;
  /** "window" (default): the range keeps its width as it moves. "cumulative": from the start up to the handle. */
  mode?: "window" | "cumulative";
  /** The range shown, from its first time up to (not including) its last, in epoch milliseconds; with `onRangeChange`. */
  range?: readonly [number, number] | null;
  /** The range at the start when `range` is not given. Missing: everything dated. */
  defaultRange?: readonly [number, number];
  onRangeChange?(range: [number, number]): void;
  /** Undated items: "show" (default) or "hide". An undated edge shows when both its ends show. */
  undated?: "show" | "hide";
  /** What to pass the view's `shown`: the nodes and edges in the range; null while nothing is dated. */
  onShownChange?(shown: GraphShown | null): void;
  /** The property read: the one "auto" chose, the one named, or null (none, or `timeOf`). */
  onPropertyChange?(property: string | null): void;
  "aria-label"?: string;
  className?: string;
}

/**
 * A histogram of a date property over the loaded graph, a range over it with two handles (one in "cumulative"), and
 * play, which steps the range forward a bin at a time (over the whole span, it grows from the first bin). It filters nothing itself: pass `onShownChange`'s value to a
 * view's `shown`. The handles are sliders that say their dates: the arrow keys move the focused one a bin, up to the
 * other, Home and End to its end, and Shift with an arrow moves the whole range.
 */
export function Timeline({
  nodes,
  edges,
  property = "auto",
  timeOf,
  mode = "window",
  range,
  defaultRange,
  onRangeChange,
  undated = "show",
  onShownChange,
  onPropertyChange,
  "aria-label": label = "Timeline",
  className,
}: TimelineProps) {
  const data = useMemo(() => graphData(nodes, edges ?? []), [nodes, edges]);
  const chosen = useMemo(() => (timeOf ? null : property === "auto" ? autoProperty([...data.nodes, ...data.edges]) : property), [data, property, timeOf]);
  const times = useMemo(() => {
    const read = (item: GraphNode | GraphEdge) => (timeOf ? timeOf(item) : chosen === null ? null : timeOfValue(item.properties[chosen], property !== "auto"));
    return { nodes: data.nodes.map(read), edges: data.edges.map(read) };
  }, [data, chosen, timeOf, property]);
  const bins = useMemo(() => {
    let [min, max] = [Infinity, -Infinity];
    for (const time of [...times.nodes, ...times.edges]) {
      if (time === null) continue;
      min = Math.min(min, time);
      max = Math.max(max, time);
    }
    return min > max ? null : binsOf(min, max);
  }, [times]);
  const counts = useMemo(() => {
    const out = new Array<number>(bins ? bins.edges.length - 1 : 0).fill(0);
    if (bins) for (const time of [...times.nodes, ...times.edges]) if (time !== null) out[binOf(bins, time)] += 1;
    return out;
  }, [bins, times]);

  const [own, setOwn] = useState<readonly [number, number] | null>(defaultRange ?? null);
  const given = range !== undefined ? range : own;
  const last = counts.length - 1;
  // The bins the range covers, both ends included
  const [from, to] = bins === null || given === null ? [0, last] : [binOf(bins, given[0]), binOf(bins, given[1] - 1)];
  const first = mode === "cumulative" ? 0 : Math.min(from, to);
  const setBins = (start: number, end: number) => {
    if (!bins) return;
    const next: [number, number] = [bins.edges[start], bins.edges[end + 1]];
    if (range === undefined) setOwn(next);
    onRangeChange?.(next);
  };

  const shown = useMemo<GraphShown | null>(() => {
    if (!bins) return null;
    const [low, high] = [bins.edges[first], bins.edges[to + 1]];
    const inside = (time: number | null) => (time === null ? undated === "show" : time >= low && time < high);
    const ids = <T extends { id: string }>(items: T[], at: (number | null)[]) => new Set(items.filter((_, i) => inside(at[i])).map((item) => item.id));
    return { nodes: ids(data.nodes, times.nodes), edges: ids(data.edges, times.edges) };
  }, [bins, first, to, undated, data, times]);
  const reportShown = useEffectEvent((value: GraphShown | null) => onShownChange?.(value));
  useEffect(() => reportShown(shown), [shown]);
  const reportProperty = useEffectEvent((value: string | null) => onPropertyChange?.(value));
  useEffect(() => reportProperty(chosen), [chosen]);

  // Play steps a bin at a time, also without reduced motion: nothing slides, so there is nothing to reduce
  const [playing, setPlaying] = useState(false);
  // Whether play grows the range from its start (cumulative, or a window over every bin) rather than sliding it
  const growing = useRef(false);
  const step = useEffectEvent(() => {
    if (to >= last) return setPlaying(false);
    setBins(growing.current ? first : first + 1, to + 1);
  });
  useEffect(() => {
    if (!playing) return;
    const timer = setTimeout(step, STEP_MS);
    return () => clearTimeout(timer);
  }, [playing, first, to]);
  const play = () => {
    if (!playing) {
      // A range over every bin grows from the first; any other starts again from the start when it is at the end
      growing.current = mode === "cumulative" || (first === 0 && to >= last);
      if (to >= last) setBins(0, growing.current ? 0 : to - first);
    }
    setPlaying(!playing);
  };

  const classes = ["gu-timeline", className].filter(Boolean).join(" ");
  if (!bins) {
    return (
      <section className={classes} aria-label={label}>
        <p className="gu-timeline-none">{chosen === null && !timeOf ? "No date property on these nodes and edges." : "Nothing here is dated."}</p>
      </section>
    );
  }
  const shownNodes = shown!.nodes as ReadonlySet<string>;
  const high = Math.max(...counts);
  const name = (k: number) => binName(bins, k);
  return (
    <section className={classes} aria-label={label}>
      <div className="gu-timeline-head">
        {chosen ? <span className="gu-timeline-property">{chosen}</span> : null}
        <span className="gu-timeline-range">{first === to ? name(first) : `${name(first)} to ${name(to)}`}</span>
        <span className="gu-timeline-count" role="status">
          {shownNodes.size} of {data.nodes.length} nodes
        </span>
        <Button size="sm" variant="ghost" className="gu-timeline-play" aria-pressed={playing} onClick={play}>
          {playing ? "Pause" : "Play"}
        </Button>
      </div>
      <div
        className="gu-timeline-chart"
        style={{ "--gu-timeline-bins": counts.length } as CSSProperties}
        onKeyDownCapture={(event) => {
          // Shift with an arrow moves the whole range a bin, its width kept, before the slider moves the one handle
          // (which it won't when that handle is against the other)
          const by = event.shiftKey && mode === "window" ? ({ ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[event.key] ?? 0) : 0;
          if (by === 0) return;
          event.preventDefault();
          event.nativeEvent.stopPropagation();
          setPlaying(false);
          const start = Math.min(Math.max(first + by, 0), last - (to - first));
          setBins(start, start + to - first);
        }}
      >
        <svg className="gu-timeline-bars" viewBox={`0 0 ${counts.length} 1`} preserveAspectRatio="none" aria-hidden="true">
          {counts.map((count, k) => (
            <rect key={k} x={k + 0.1} width={0.8} y={1 - count / high} height={count / high} data-in={k >= first && k <= to ? "" : undefined} />
          ))}
        </svg>
        <div className="gu-timeline-band" style={{ left: `${(100 * first) / counts.length}%`, width: `${(100 * (to - first + 1)) / counts.length}%` }} />
        <Slider
          className="gu-timeline-slider"
          min={0}
          max={last}
          step={1}
          largeStep={1}
          value={mode === "cumulative" ? to : [first, to]}
          format={name}
          aria-label={label}
          onValueChange={(next) => {
            setPlaying(false);
            if (typeof next === "number") return setBins(0, next);
            // A key or a drag moves the one handle (the slider pattern), which stops at the other: they never cross
            let [start, end] = next;
            if (start > end) [start, end] = start !== first ? [end, end] : [start, start];
            setBins(start, end);
          }}
        >
          <SliderControl className="gu-timeline-control">
            <SliderTrack className="gu-timeline-track">
              {mode === "cumulative" ? (
                <SliderThumb className="gu-timeline-thumb" aria-label="Up to" />
              ) : (
                <>
                  <SliderThumb className="gu-timeline-thumb" index={0} aria-label="From" />
                  <SliderThumb className="gu-timeline-thumb" index={1} aria-label="To" />
                </>
              )}
            </SliderTrack>
          </SliderControl>
        </Slider>
      </div>
      <div className="gu-timeline-axis" aria-hidden="true">
        <span>{name(0)}</span>
        <span>{name(last)}</span>
      </div>
    </section>
  );
}
