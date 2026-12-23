// Renders the link preview image (Open Graph: laid out at 1200x627, LinkedIn's size, and drawn at twice the pixels,
// 2400x1254, so text stays sharp when it is scaled down) into docs/assets/og/kosmeo.png, as grafeo.dev does.
// The card is scripts/og/card.html with the site's dark tokens and fonts, the kosmeo mark and wordmark and a gallery tile's graph
// without its frame and captions, so the preview follows the site. Commit the PNG.
//   node scripts/og.ts            (after scripts/examples.ts --gallery when the tile changed; OG_TILE=<tile> tries another)
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { TILES } from "./gallery.ts";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TILE = process.env.OG_TILE ?? "netscience-springs";
const tile = TILES.find((t) => t.id === TILE);
if (!tile) throw new Error(`${TILE} is not a gallery tile`);
const OUT = join(ROOT, "docs", "assets", "og", "kosmeo.png");

const dark: Record<string, string> = JSON.parse(readFileSync(join(ROOT, "docs/assets/tokens.json"), "utf8")).dark;
const tokens = `:root { ${Object.entries(dark).map(([name, value]) => `--${name}: ${value};`).join(" ")} }`;
const card = readFileSync(join(ROOT, "scripts/og/card.html"), "utf8");
const mark = readFileSync(join(ROOT, "scripts/og/kosmeo-mark-dark.svg"), "utf8");
const wordmark = readFileSync(join(ROOT, "scripts/og/kosmeo-wordmark-dark.svg"), "utf8");
// The tile's drawing alone: its frame and texts go, and its title
const graph = readFileSync(join(ROOT, `examples/${tile.graph}/${TILE}-dark.svg`), "utf8")
  .replace(/<title>.*?<\/title>/s, "")
  .replace(/<rect x="\.5" y="\.5"[^>]*\/>/, "")
  .replace(/<text[^>]*>.*?<\/text>/gs, "");
if (/<text|<rect x="\.5"/.test(graph)) throw new Error(`${TILE}: frame or captions left in the tile`);

// The card and the site's fonts, served so the page loads them as the site does
const FONTS = join(ROOT, "docs/stylesheets/fonts");
const server = createServer((req, res) => {
  const name = req.url!.startsWith("/fonts/") ? req.url!.slice(7) : "";
  if (req.url === "/card.html") res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(card);
  else if (/^[\w-]+\.woff2$/.test(name)) res.writeHead(200, { "content-type": "font/woff2" }).end(readFileSync(join(FONTS, name)));
  else res.writeHead(404).end();
});
await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
const { port } = server.address() as { port: number };

const browser = await chromium.launch({ channel: "chromium" });
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 627 }, deviceScaleFactor: 2 });
  await page.goto(`http://127.0.0.1:${port}/card.html`, { waitUntil: "networkidle" });
  await page.evaluate(
    ({ tokens, mark, wordmark, graph }) => {
      document.getElementById("tokens")!.textContent = tokens;
      document.getElementById("mark")!.innerHTML = mark;
      document.getElementById("wordmark")!.innerHTML = wordmark;
      document.getElementById("graph")!.innerHTML = graph;
    },
    { tokens, mark, wordmark, graph },
  );
  await page.evaluate(() => document.fonts.ready);
  const missing = await page.evaluate(() => ["700 40px 'Instrument Sans'", "400 24px 'Instrument Sans'", "20px 'JetBrains Mono'"].filter((f) => !document.fonts.check(f)));
  if (missing.length) throw new Error(`fonts not loaded: ${missing.join(", ")}`);
  await page.screenshot({ path: OUT, clip: { x: 0, y: 0, width: 1200, height: 627 } });
  console.log(`wrote ${OUT}`);
} finally {
  await browser.close();
  server.close();
}
