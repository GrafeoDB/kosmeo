// One cell in a process of its own: `node js/node.ts GRAPH SPEC OUT`, the positions to OUT.0.bin and on, the rest to
// stdout as JSON.
import { readFileSync, writeFileSync } from "node:fs";
import { cell } from "./cell.ts";

const [file, spec, out] = process.argv.slice(2);
const { nodes, edges, groups } = JSON.parse(readFileSync(file, "utf8"));
const { positions, ...timed } = await cell({ nodes, edges: Uint32Array.from(edges), groups }, JSON.parse(spec));
positions.forEach((p, i) => writeFileSync(`${out}.${i}.bin`, p));
// Some libraries log to stdout: the result is the last line
console.log(`\n${JSON.stringify({ ...timed, runs: positions.length, peakMb: process.resourceUsage().maxRSS / 1024 })}`);
process.exit(0);
