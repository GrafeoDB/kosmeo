// Judges every pair of layouts and writes one Markdown table per family from the raw results.

export interface Cell {
  family: string;
  environment: string;
  graph: string;
  nodes: number;
  edges: number;
  layout: string;
  /** The kosmeo preset this run was given the time of; its speed isn't judged, its drawing is. */
  matchedTo?: string;
  status: "ok" | "timeout" | "failed" | "skipped";
  note?: string;
  settings?: string;
  coldMs?: number;
  /** The median of the warm runs. */
  ms?: number;
  iterations?: number;
  /** Peak memory of the process, or in the browser the WebAssembly memory and the JavaScript heap after the run. */
  memoryMb?: number;
  /** The medians over the runs. */
  crossings?: number;
  stress?: number;
  overlaps?: number;
  spread?: number;
  /** Overlaps with every drawing at the same mean edge length; shown, not judged. */
  overlapsEdge?: number;
  [more: string]: unknown;
}

const MEASURES = ["crossings", "stress", "overlaps", "spread"] as const;
/** Two values this close count as equal. */
const EQUAL = 1.01;
/** A matched run further than this from kosmeo's time, either way, wasn't given equal time. */
const MATCHED = 1.25;

export interface Verdict {
  outcome: "win" | "loss" | "mixed";
  /** What kosmeo is behind on and ahead on, with the numbers. */
  behind: string[];
  ahead: string[];
}

/**
 * kosmeo's layout against a rival's on the same graph in the same environment. A win takes both: faster, and no
 * measure worse. Behind on everything that differs is a loss, anything between is mixed. A rival given kosmeo's time
 * is judged on the drawing alone; one that didn't finish where kosmeo did has lost.
 */
export function judge(kosmeo: Cell, rival: Cell): Verdict {
  const behind: string[] = [];
  const ahead: string[] = [];
  if (rival.status !== "ok") return { outcome: "win", behind, ahead: [rival.status] };
  if (!rival.matchedTo) {
    const [ours, theirs] = [kosmeo.ms!, rival.ms!];
    const times = (ratio: number) => `${ratio.toFixed(1)}x`;
    if (ours > theirs * EQUAL) behind.push(`speed ${times(ours / Math.max(theirs, 0.01))} slower`);
    else if (theirs > ours * EQUAL) ahead.push(`speed ${times(theirs / Math.max(ours, 0.01))} faster`);
  }
  for (const measure of MEASURES) {
    const [ours, theirs] = [kosmeo[measure]!, rival[measure]!];
    const text = `${measure} ${number(ours)} against ${number(theirs)}`;
    if (ours > theirs * EQUAL) behind.push(text);
    else if (theirs > ours * EQUAL) ahead.push(text);
  }
  return { outcome: behind.length === 0 ? "win" : ahead.length === 0 ? "loss" : "mixed", behind, ahead };
}

export function number(value: number | undefined): string {
  if (value === undefined || value === null) return "";
  if (Number.isInteger(value)) return value.toLocaleString("en-US");
  return value >= 100 ? Math.round(value).toLocaleString("en-US") : value.toPrecision(3);
}

const name = (cell: Cell) => (cell.matchedTo ? `${cell.layout} (in ${cell.matchedTo}'s time)` : cell.layout);

/**
 * A failure may be the harness's own, and a matched run can spend its time on finding the iterations: neither says
 * anything about the library, so neither counts as a win for kosmeo.
 */
function judgeable(c: Cell, cells: Cell[]): boolean {
  if (!c.matchedTo) return c.status === "ok" || c.status === "timeout";
  const own = cells.find((k) => k.layout === `kosmeo ${c.matchedTo}` && k.environment === c.environment && k.graph === c.graph);
  return c.status === "ok" && own?.ms !== undefined && Math.max(c.ms! / own.ms, own.ms / c.ms!) <= MATCHED;
}

/** Every verdict of a family: each kosmeo layout against each rival beside it. */
export function verdicts(cells: Cell[]): { kosmeo: Cell; rival: Cell; verdict: Verdict }[] {
  const own = cells.filter((c) => c.layout.startsWith("kosmeo ") && c.status === "ok");
  return own.flatMap((kosmeo) =>
    cells
      .filter((c) => !c.layout.startsWith("kosmeo ") && c.environment === kosmeo.environment && c.graph === kosmeo.graph)
      .filter((c) => judgeable(c, cells) && (!c.matchedTo || `kosmeo ${c.matchedTo}` === kosmeo.layout))
      .map((rival) => ({ kosmeo, rival, verdict: judge(kosmeo, rival) })),
  );
}

/** The environments where kosmeo ran and the matrix has no library to compare it with. */
function withoutRival(cells: Cell[]): string[] {
  const all = new Set(cells.map((c) => c.environment));
  const compared = new Set(cells.filter((c) => !c.layout.startsWith("kosmeo ")).map((c) => c.environment));
  return [...all].filter((environment) => !compared.has(environment));
}

export function table(family: string, cells: Cell[], meta: { trial: boolean; lines: string[] }): string {
  const judged = verdicts(cells);
  const late = judged.filter((j) => j.rival.status === "timeout").length;
  const count = (outcome: string) => judged.filter((j) => j.verdict.outcome === outcome).length;
  const unjudged = cells.filter((c) => c.status !== "skipped" && !judgeable(c, cells)).length;
  const alone = withoutRival(cells);
  const out = [`# ${family}${meta.trial ? " (trial)" : ""}`, ""];
  if (meta.trial) out.push("**Trial numbers**: few runs, on a machine with other work on it. Only the real run counts.", "");
  out.push(...meta.lines.map((line) => `- ${line}`), "");
  out.push(
    `Every number is better when lower. Against each rival in the same environment, kosmeo has ${count("win")} wins ` +
      `(faster and no measure worse; ${late} of them over a rival that ran out of time), ${count("mixed")} mixed and ${count("loss")} losses (no better on anything).` +
      (unjudged ? ` ${unjudged} runs aren't judged: they failed, or weren't given equal time.` : ""),
    "",
    ...(alone.length > 0 ? [`No competitor in: ${alone.join(", ")}. That isn't a win.`, ""] : []),
    "## Not won",
    "",
  );
  // Losses first, then the most behind
  const lead = ({ verdict }: (typeof judged)[number]) => verdict.ahead.length - verdict.behind.length;
  const open = ["loss", "mixed"].flatMap((outcome) =>
    judged.filter((j) => j.verdict.outcome === outcome).sort((a, b) => lead(a) - lead(b)),
  );
  if (open.length === 0) out.push("None.", "");
  else {
    out.push("| Outcome | Graph | Environment | kosmeo | Against | Behind on | Ahead on |", "| --- | --- | --- | --- | --- | --- | --- |");
    for (const { kosmeo, rival, verdict } of open)
      out.push(
        `| ${verdict.outcome} | ${kosmeo.graph} | ${kosmeo.environment} | ${kosmeo.layout.replace("kosmeo ", "")} | ${name(rival)} | ` +
          `${verdict.behind.join("; ")} | ${verdict.ahead.join("; ")} |`,
      );
    out.push("");
  }
  out.push(
    "## Every run",
    "",
    "| Graph | Nodes / edges | Environment | Layout | Runs | Cold ms | Warm ms | Crossings | Stress | Overlaps | Edge spread | Overlaps, edges alike | Memory MB |",
    "| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
  );
  for (const c of cells) {
    const numbers =
      c.status === "ok"
        ? [c.runs as number, c.coldMs, c.ms, ...MEASURES.map((m) => c[m]), c.overlapsEdge, c.memoryMb].map((v) => number(v as number)).join(" | ")
        : `${c.note ?? c.status} |  |  |  |  |  |  |  | `;
    out.push(`| ${c.graph} | ${number(c.nodes)} / ${number(c.edges)} | ${c.environment} | ${name(c)} | ${numbers} |`);
  }
  const settings = new Map(cells.filter((c) => c.settings).map((c) => [c.layout, c.settings]));
  out.push("", "## Settings", "", ...[...settings].map(([layout, text]) => `- ${layout}: ${text}`), "");
  return out.join("\n");
}
