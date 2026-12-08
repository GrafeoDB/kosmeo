// Checks that a published kosmeo loads from the CDNs and lays out: jsDelivr's ESM build and esm.sh, each imported by
// URL. Run with Deno after the npm publish: deno run --allow-net scripts/check-cdn.ts <version>
const version = Deno.args[0];
if (!version) throw new Error("usage: deno run --allow-net scripts/check-cdn.ts <version>");
const failures: string[] = [];
for (const url of [`https://cdn.jsdelivr.net/npm/kosmeo@${version}/+esm`, `https://esm.sh/kosmeo@${version}`]) {
  try {
    // The classes are bound once init() resolves, so read them from the module after it
    const kosmeo = await import(url);
    await kosmeo.default();
    const options = new kosmeo.Options();
    options.preset = "classic";
    const result = await kosmeo.runLayout(3, new Uint32Array([0, 1, 1, 2]), options);
    if (result.positions.length !== 6 || !result.positions.every(Number.isFinite)) failures.push(`${url}: positions ${result.positions}`);
    else console.log(`ok: ${url}`);
  } catch (e) {
    failures.push(`${url}: ${e}`);
  }
}
if (failures.length) {
  console.error(failures.join("\n"));
  Deno.exit(1);
}
