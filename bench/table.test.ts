import assert from "node:assert/strict";
import { test } from "node:test";
import { judge, table, verdicts, type Cell } from "./table.ts";

const cell = (layout: string, given: Partial<Cell> = {}): Cell => ({
  family: "force", environment: "node", graph: "g", nodes: 10, edges: 20, layout, status: "ok",
  ms: 100, crossings: 10, stress: 0.1, overlaps: 0, spread: 0.5, ...given,
});
const ours = cell("kosmeo classic");

test("a win takes speed and every measure", () => {
  assert.equal(judge(ours, cell("a", { ms: 200 })).outcome, "win");
  assert.equal(judge(ours, cell("a", { ms: 200, crossings: 9 })).outcome, "mixed");
  assert.equal(judge(ours, cell("a", { ms: 50 })).outcome, "loss");
  // One crossing against none is worse, whatever the share
  assert.deepEqual(judge(cell("kosmeo classic", { crossings: 1 }), cell("a", { ms: 200, crossings: 0 })).behind, ["crossings 1 against 0"]);
});

test("matched time judges the drawing alone, and only against its own preset", () => {
  const matched = cell("a", { ms: 90, matchedTo: "classic" });
  assert.equal(judge(ours, matched).outcome, "win");
  const pairs = verdicts([ours, cell("kosmeo multilevel"), matched]);
  assert.deepEqual(pairs.map((p) => p.kosmeo.layout), ["kosmeo classic"]);
  // Far from kosmeo's time, it isn't matched
  assert.equal(verdicts([ours, { ...matched, ms: 170 }, { ...matched, ms: 50 }]).length, 0);
});

test("only a rival's own timeout is a loss for it", () => {
  const late = cell("a", { status: "timeout" });
  assert.equal(judge(ours, late).outcome, "win");
  // Not run, broken (perhaps by the harness), or out of time while the harness looked for its iterations
  const unjudged = [
    cell("b", { status: "skipped" }),
    cell("c", { status: "failed" }),
    cell("d", { status: "timeout", matchedTo: "classic" }),
  ];
  assert.deepEqual(verdicts([ours, late, ...unjudged]).map((v) => v.rival.layout), ["a"]);
  assert.match(table("force", [ours, ...unjudged], { trial: false, lines: [] }), /2 runs aren't judged/);
});

test("losses come first, and a trial says so", () => {
  const text = table("force", [ours, cell("a", { ms: 90, crossings: 20 }), cell("b", { ms: 50 })], { trial: true, lines: [] });
  assert.ok(text.indexOf("| loss |") < text.indexOf("| mixed |"));
  assert.match(text, /\(trial\)/);
  assert.match(table("force", [ours, cell("a", { status: "timeout" })], { trial: false, lines: [] }), /1 wins \(.*1 of them/);
});

test("an environment without a rival is named, and is no win", () => {
  const python = cell("kosmeo classic", { environment: "python" });

  const text = table("force", [ours, cell("a", { ms: 200 }), python], { trial: false, lines: [] });

  assert.match(text, /1 wins/);
  assert.match(text, /No competitor in: python\./);
  assert.doesNotMatch(table("force", [ours, cell("a", { status: "skipped" })], { trial: false, lines: [] }), /No competitor/);
});
