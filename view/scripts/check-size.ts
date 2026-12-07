// The kit's bundle budget: every file in dist/, gzipped at level 9, summed, against `sizeBudget`
// in package.json. Run after the build.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const view = fileURLToPath(new URL("..", import.meta.url));
const budget: number = JSON.parse(readFileSync(join(view, "package.json"), "utf8")).sizeBudget;
const files = readdirSync(join(view, "dist"), { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile());
const bytes = files.reduce((sum, entry) => sum + gzipSync(readFileSync(join(entry.parentPath, entry.name)), { level: 9 }).length, 0);

console.log(`kosmeo-view dist: ${bytes} bytes gzipped, budget ${budget}`);
if (!(bytes <= budget)) {
  console.error(`kosmeo-view's dist is over its budget by ${bytes - budget} bytes`);
  process.exit(1);
}
