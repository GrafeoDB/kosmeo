"""Finish the plain-JavaScript build and the switching entry of the kosmeo package (design section 13).

build-wasm.sh and .ps1 compile the engine for WASM without SIMD (wasm2js has none), bind it with wasm-bindgen's
bundler target into <pkg>/js and turn the module into JavaScript with binaryen's wasm2js. This script then:

- points the glue at the JavaScript module (`kosmeo_bg.wasm.js`) instead of the `.wasm`;
- makes the glue's memory views follow wasm2js's memory: a WASM memory that grows detaches its old buffer, which
  wasm-bindgen's view caches watch for; wasm2js's grows into a new buffer and leaves the old one attached, so the
  caches would keep writing into the old one;
- writes `js/index.js` (the WASM build's API: `init()` resolves at once), `wasm.js` (the WASM build, `kosmeo/wasm`),
  `asset/index.js` (the WASM build with its module as a file, `kosmeo/asset`) and the package's main entry `index.js`, which loads the WASM build and switches to the JS build when the page refuses
  WebAssembly. `js/index.js` and `wasm.js` hand out an `Options` that refuses a value of the wrong type, which the
  generated setters would coerce (a string seed to 0, any string to `true`). `wasm.js` and `asset/index.js` also give
  the main entry's `backend()`, so JSR (whose `kosmeo` is the WASM build, without the JS fallback) has its whole API;
- emits the runner (`crates/bindings/wasm/runner.ts`, written by hand) into the package as `runner.js`, and has each
  entry export `runLayout` bound to its own `Layout`.

The TypeScript sources (the runner, and `entries.ts` through `--strip`) become JavaScript through Node's own
`stripTypeScriptTypes`: they use erasable syntax only, so the output is the source with its types blanked out.

Every patch must find its pattern, so a wasm-bindgen upgrade that changes the glue fails here, not in a browser.

Usage: python scripts/build_js.py <pkg-dir>
       python scripts/build_js.py --strip <source.ts> <out.js>
"""

import re
import subprocess
import sys
from pathlib import Path

STRIP = """
const { stripTypeScriptTypes } = require("node:module");
const { readFileSync, writeFileSync } = require("node:fs");
const [source, out] = process.argv.slice(1);
if (!stripTypeScriptTypes) {
  console.error(`Node ${process.versions.node} can't strip TypeScript: build with Node 22.18 or newer`);
  process.exit(1);
}
writeFileSync(out, stripTypeScriptTypes(readFileSync(source, "utf8")));
"""


def strip_types(source: Path, out: Path) -> None:
    """Writes `source` (TypeScript, erasable syntax only) to `out` as JavaScript, with Node's type stripping."""
    # --no-warnings: stripTypeScriptTypes is still flagged experimental in Node 22
    subprocess.run(["node", "--no-warnings", "-e", STRIP, str(source), str(out)], check=True)
    # The types leave blanks behind: trailing spaces and empty lines, which ship for nothing
    lines = [line.rstrip() for line in out.read_text(encoding="utf-8").splitlines()]
    text = re.sub(r"\n{3,}", "\n\n", "\n".join(lines)).strip("\n") + "\n"
    out.write_text(text, encoding="utf-8")


if sys.argv[1] == "--strip":
    strip_types(Path(sys.argv[2]), Path(sys.argv[3]))
    sys.exit(0)

pkg = Path(sys.argv[1])
js = pkg / "js"


def patch(path: Path, pattern: str, replacement: str, at_least: int = 1) -> None:
    source = path.read_text(encoding="utf-8")
    patched, count = re.subn(pattern, replacement, source)
    if count < at_least:
        sys.exit(
            f"{path}: pattern {pattern!r} found {count} times, expected {at_least}; check the wasm-bindgen version"
        )
    path.write_text(patched, encoding="utf-8")


patch(js / "kosmeo.js", r'"\./kosmeo_bg\.wasm"', '"./kosmeo_bg.wasm.js"')
# The typed-array views: renew when the memory's buffer is another one, not only when it was detached
patch(
    js / "kosmeo_bg.js",
    r"(cached\w+Memory0)\.byteLength === 0",
    r"\1.buffer !== wasm.memory.buffer",
    at_least=3,
)
patch(
    js / "kosmeo_bg.js",
    r"cachedDataViewMemory0\.buffer\.detached === true \|\| \(cachedDataViewMemory0\.buffer\.detached === undefined && "
    r"cachedDataViewMemory0\.buffer !== wasm\.memory\.buffer\)",
    "cachedDataViewMemory0.buffer !== wasm.memory.buffer",
)
for leftover in ["kosmeo_bg.wasm", "kosmeo_bg.wasm.d.ts", "stripped.wasm"]:
    (js / leftover).unlink(missing_ok=True)

# The error guard both entries export: a plain check of name and code, so it holds across realms (a worker's errors)
IS_KOSMEO_ERROR = """
/** Whether `e` is an error kosmeo threw: named "KosmeoError", with a string `code` and a `detail` object. */
export function isKosmeoError(e) {
  return (
    typeof e === "object" && e !== null && e.name === "KosmeoError" && typeof e.code === "string" &&
    typeof e.detail === "object" && e.detail !== null
  );
}
"""
CODES = [
    "EdgeOutOfRange",
    "LengthMismatch",
    "DialOutOfRange",
    "OptionOutOfRange",
    "Unsupported",
    "TooLarge",
    "NotImplemented",
    "EngineNotEnabled",
    "NoPrevious",
    "UnknownName",
    "UnknownPreset",
    "UnknownTerm",
    "InvalidOption",
    "InvalidState",
]
ERROR_TYPES = f"""
/** A KosmeoError's `code`: the Rust error's variant, "InvalidOption" for an option of the wrong shape or type, or "InvalidState" from `runLayout`'s `control` once the run is over. */
export type KosmeoErrorCode = {" | ".join(f'"{code}"' for code in CODES)};
/** What the Layout constructor throws, and `drag` and `release`; once a layout starts, nothing else throws. */
export interface KosmeoError extends Error {{
  name: "KosmeoError";
  code: KosmeoErrorCode;
  /** The error's values by name, such as `{{ layout, limit, nodeCount }}` for TooLarge or `{{ option }}` for InvalidOption. */
  detail: Record<string, unknown>;
}}
/** Whether `e` is an error kosmeo threw. */
export function isKosmeoError(e: unknown): e is KosmeoError;
"""

# Each Options setter's declared type, read from the declarations so it follows the Rust fields; the `any` ones
# (budget, gravity, hide, leafStacking, subtreeRows) are checked in Rust
declared = re.search(
    r"export class Options \{(.*?)\n\}",
    (pkg / "kosmeo.d.ts").read_text(encoding="utf-8"),
    re.DOTALL,
)
if declared is None:
    sys.exit(f"{pkg / 'kosmeo.d.ts'}: no Options class; check the wasm-bindgen version")
KINDS = {
    name: kind.replace(" | null | undefined", "")
    for name, kind in re.findall(r"set (\w+)\(value: ([^)]+)\);", declared.group(1))
}
if len(KINDS) < 40:
    sys.exit(
        f"{pkg / 'kosmeo.d.ts'}: {len(KINDS)} Options setters found, expected 40 or more"
    )
# The u32 fields, which the glue wraps with `>>> 0` (-1 to 4294967295, 1.5 to 1): an integer in range or refused
glue = (pkg / "kosmeo.js").read_text(encoding="utf-8")
U32 = re.findall(
    r"\n    set (\w+)\(arg0\) \{\n[^\n]*\(arg0\) >>> 0\);\n    \}",
    glue[glue.index("export class Options") :],
)
if len(U32) < 10:
    sys.exit(
        f"{pkg / 'kosmeo.js'}: {len(U32)} u32 Options setters found, expected 10 or more"
    )
INTEGER = "integer 0..4294967295"
KINDS.update(dict.fromkeys(U32, INTEGER))
KIND_TABLE = ",\n".join(f'  {name}: "{kind}"' for name, kind in sorted(KINDS.items()))
GUARD = (
    """
// The declared type of every Options field the glue would coerce instead of refusing
const KINDS = {
"""
    + KIND_TABLE
    + """,
};
const fits = (value, kind) => {
  if (kind === "number" || kind === "boolean" || kind === "string") return typeof value === kind;
  if (kind === "integer 0..4294967295") return Number.isSafeInteger(value) && value >= 0 && value <= 4294967295;
  if (kind === "string[]") return Array.isArray(value) && value.every((v) => typeof v === "string");
  // "Float32Array | number[]" and the like; the tag, not instanceof, so arrays from another realm count
  const array = kind.split(" | ")[0];
  return Object.prototype.toString.call(value) === `[object ${array}]` || (Array.isArray(value) && value.every((v) => typeof v === "number"));
};
// Options with every typed field checked before the glue's setter: a wrong type throws an InvalidOption KosmeoError
const guarded = (Raw) => {
  // No other keys: a misspelt or renamed option throws (a TypeError, as in strict code) instead of being dropped
  class Options extends Raw {
    constructor(...args) {
      super(...args);
      Object.preventExtensions(this);
    }
  }
  // Removed in 0.2.0: edge weights are `edgeWeights`, and the terms take `dials`
  Object.defineProperty(Options.prototype, "weights", {
    configurable: true,
    set() {
      throw Object.assign(new Error("invalid option weights: renamed to edgeWeights (edge weights); the terms take dials"), {
        name: "KosmeoError",
        code: "InvalidOption",
        detail: { option: "weights", renamed: "edgeWeights" },
      });
    },
  });
  for (const [name, kind] of Object.entries(KINDS)) {
    const own = Object.getOwnPropertyDescriptor(Raw.prototype, name);
    Object.defineProperty(Options.prototype, name, {
      configurable: true,
      get: own.get,
      set(value) {
        if (value != null && !fits(value, kind)) {
          const got = Array.isArray(value) ? "an array of other values" : typeof value;
          throw Object.assign(new Error(`invalid option ${name}: expected ${kind}, got ${got}`), {
            name: "KosmeoError",
            code: "InvalidOption",
            detail: { option: name, expected: kind },
          });
        }
        own.set.call(this, value);
      },
    });
  }
  return Options;
};
// The module's static text for a hidden type nothing carries (UNCARRIED in kosmeo-wasm), rethrown naming the type
const UNCARRIED = "hide names a type that no node or edge carries";
// A Layout that names what the module leaves out of its message: an unknown tuning key (the module reports only its
// value, so each key is tried on its own) and a hidden type nothing carries
const naming = (Raw, Options) =>
  class Layout extends Raw {
    constructor(nodeCount, edges, options) {
      try {
        super(nodeCount, edges, options);
      } catch (e) {
        if (e?.message === UNCARRIED) {
          for (const key of ["node", "edge"]) {
            const typed = key === "node" ? options.nodeType : options.edgeType;
            const name = [options.hide?.[key] ?? []].flat().find((n) => !typed?.includes(options.types.indexOf(n)));
            if (name != null) {
              e.message = `hide.${key}: no ${key} has type ${JSON.stringify(name)}`;
              e.detail.type = name;
              break;
            }
          }
        }
        const keys = e?.code === "OptionOutOfRange" && e.detail?.option === "tuning" ? Object.entries(options.tuning) : [];
        for (const [key, value] of keys) {
          const probe = new Options();
          try {
            probe.tuning = { [key]: value };
            new Raw(1, [], probe).free();
          } catch (alone) {
            if (alone?.detail?.option === "tuning") {
              e.message = `unknown tuning key ${JSON.stringify(key)}; see the tuning table for the names`;
              e.detail.key = key;
              break;
            }
          } finally {
            probe.free();
          }
        }
        throw e;
      }
    }
  };
"""
)

# The runner, one hand-written module the three entries share
BINDING = Path(__file__).parent.parent / "crates/bindings/wasm"
strip_types(BINDING / "runner.ts", pkg / "runner.js")
# The GPU driver and its kernels
(pkg / "gpu").mkdir(exist_ok=True)
for module in ("levels", "driver", "kernels"):
    strip_types(BINDING / "gpu" / f"{module}.ts", pkg / "gpu" / f"{module}.js")
# Every entry imports these. Vite 5 to 7 bundle an app's worker as an IIFE, which refuses to split off a chunk
for shared in (pkg / "runner.js", *(pkg / "gpu").glob("*.js")):
    if re.search(r"\bimport\(", shared.read_text(encoding="utf-8")):
        sys.exit(f"{shared}: a dynamic import stops an app that runs kosmeo in its own worker from building")
(pkg / "gpu" / "levels.d.ts").write_text(
    """/** The GPU side of one run. */
export interface GpuLevels {
  /**
   * Whether a GPU is still opening or waking behind the run. Yield to the page's other tasks then (a MessageChannel
   * message, not `scheduler.yield`), or it can't.
   */
  readonly opening: boolean;
  /**
   * Call it before each `step`: runs the level the layout is about to start on the GPU, if it goes there. True when it
   * did: then call it again before the next `step`. False: `step`. After every slice, with the layout showing it, `next`
   * says whether to go on, to hand the level back as it stands (`level` is then true), or to drop it (false).
   */
  level(next?: () => "go" | "hand back" | "drop"): Promise<boolean>;
}
/**
 * For a caller that steps a `Layout` itself; `runLayout` does all this. `device` and `preset` are the options' own, the
 * Layout made without the `device` "gpu" it refuses. Rejects for "gpu" where none can run the layout (Unsupported).
 */
export function gpuLevels(
  layout: import("../kosmeo.js").Layout,
  nodeCount: number,
  device?: string | null,
  preset?: string | null,
): Promise<GpuLevels>;
""",
    encoding="utf-8",
)
RUNNER_TYPES = """
/** How far a run is, as `Layout.progress()` gives it. */
export interface Progress {
  fraction: number;
  iterations: number;
  expectedIterations: number | null;
  level: number;
  levels: number;
}
/** A frame of a run: the positions as `Layout.positions()` gives them (a copy, to transfer), and the progress. */
export interface Frame {
  positions: Float32Array;
  progress: Progress;
}
/** How runLayout runs a layout. */
export interface RunOptions {
  /** Milliseconds of work between yields to the event loop, a finite number; 6 unless set. */
  sliceMs?: number;
  /** Called with a frame at most every `frameMs` and always at a level change. */
  onFrame?: (frame: Frame) => void;
  /** The least milliseconds between frames; 100 unless set. */
  frameMs?: number;
  /** `false`: no `onFrame` calls, the same slicing; `true` unless set. */
  frames?: boolean;
  /** Aborting stops the run at the next chunk and rejects with a DOMException named "AbortError". */
  signal?: AbortSignal;
  /**
   * Aborting ends the run early at the next chunk and resolves with its finished, clean result of the work done
   * (`Layout.finish()`), `chosen.stopped` reporting `{ early: true, fraction }` only when the run was not already
   * complete. For a caller's own time limit.
   */
  stop?: AbortSignal;
  /** The positions to start from, passed as `previous` with no pins (`classic`); other presets refuse it. */
  resumeFrom?: Float32Array | number[] | null;
  /**
   * An object the runner fills before the first chunk: `canDrag` and the live layout's `drag` and `release`, which
   * take effect at the next chunk. Once the run is freed (done, aborted or failed) they throw `InvalidState`: drag a
   * finished layout with a `Layout` of your own.
   */
  control?: Partial<RunControl>;
}
/** What runLayout puts in `run.control`. */
export interface RunControl {
  /** Whether the layout drags, as `Layout.canDrag`. */
  canDrag: boolean;
  /** `Layout.drag` on the live layout. */
  drag(node: number, x: number, y: number): void;
  /** `Layout.release` on the live layout. */
  release(node: number, unpin?: boolean): void;
}
/**
 * Lays out a graph in slices, on the GPU where `options.device` and the page allow it, yielding to the event loop between them: the constructor's arguments, then how to run.
 * Resolves to the same result as `new Layout(...)`, stepped to done, `result()`; the caller frees it. Rejects with the
 * constructor's KosmeoError (InvalidOption for a `sliceMs` that isn't finite, Unsupported for `device: "gpu"` where no
 * GPU can run the layout), or with an AbortError. A `stop` resolves
 * early with the result of the work done.
 */
export function runLayout(
  nodeCount: number,
  edges: Uint32Array | number[],
  options: import("./kosmeo.js").Options,
  run?: RunOptions,
): Promise<import("./kosmeo.js").LayoutResult>;
"""

(js / "index.js").write_text(
    """// The plain-JavaScript build of kosmeo (wasm2js), for pages that refuse WebAssembly: the same API and the same
// bytes as the WASM build, about 1.8 times slower. init() resolves at once; there is no module to instantiate.
import { Layout as RawLayout, Options as Raw } from "./kosmeo.js";
import { runner } from "../runner.js";
export { LayoutResult, presetDials, layoutName, presetNames } from "./kosmeo.js";

export default async function init() {}
"""
    + GUARD
    + """export const Options = guarded(Raw);
export const Layout = naming(RawLayout, Options);
export const runLayout = runner(() => Layout);
"""
    + IS_KOSMEO_ERROR,
    encoding="utf-8",
)
(js / "index.d.ts").write_text(
    """export { Layout, LayoutResult, Options, presetDials, layoutName, presetNames } from "./kosmeo.js";
/** Resolves at once: the JavaScript build has no module to instantiate. */
export default function init(): Promise<void>;
"""
    + ERROR_TYPES
    + RUNNER_TYPES,
    encoding="utf-8",
)


def wasm_entry(path: Path, about: str, runner: str) -> None:
    """A WASM entry over the glue beside it: the glue's API, with an Options that refuses a wrong type."""
    path.write_text(
        f"""// {about}
import {{ Layout as RawLayout, Options as Raw }} from "./kosmeo.js";
import initGlue, {{ initSync as initGlueSync }} from "./kosmeo.js";
import {{ runner }} from "{runner}";
export * from "./kosmeo.js";
let ready = false;

/** Loads the engine (the glue's init); later calls resolve at once. */
export default async function init(module_or_path) {{
  const output = await initGlue(module_or_path);
  ready = true;
  return output;
}}

/** The glue's initSync, which backend() then reports as init()'s. */
export function initSync(module) {{
  const output = initGlueSync(module);
  ready = true;
  return output;
}}

/** Which build init() loaded: "wasm" once it has resolved; null before. As the main entry's, which can also say "js". */
export function backend() {{
  return ready ? "wasm" : null;
}}
"""
        + GUARD
        + """export const Options = guarded(Raw);
export const Layout = naming(RawLayout, Options);
// Like the classes, it needs init() to have resolved
export const runLayout = runner(() => Layout);
"""
        + IS_KOSMEO_ERROR,
        encoding="utf-8",
    )
    path.with_name(path.stem + ".d.ts").write_text(
        """export * from "./kosmeo.js";
export { default } from "./kosmeo.js";
/** Which build init() loaded: "wasm" once it has resolved; null before. */
export function backend(): "wasm" | "js" | null;
"""
        + ERROR_TYPES
        + RUNNER_TYPES,
        encoding="utf-8",
    )


wasm_entry(
    pkg / "wasm.js",
    "The WASM build of kosmeo on its own (`kosmeo/wasm`), the module inlined as base64.",
    "./runner.js",
)
# `kosmeo/asset`: the same build with the module as a file beside the glue (build-wasm copies both into asset/).
# init() fetches it with WebAssembly.instantiateStreaming, falling back to arrayBuffer() where the server's MIME type
# isn't application/wasm; a worker then skips the decoding of about 1 MB of base64 before its first step
wasm_entry(
    pkg / "asset" / "index.js",
    "The WASM build of kosmeo with its module as a separate file (`kosmeo/asset`): init() fetches `kosmeo_bg.wasm`\n"
    "// beside this file, or takes `{ module_or_path }` (a URL, a Response, or the bytes, as in Node).",
    "../runner.js",
)
MAIN = (
    """// The kosmeo entry. init() loads the WASM build; where the page refuses WebAssembly (a Content-Security-Policy
// without 'wasm-unsafe-eval', or no WebAssembly at all) it loads the plain-JavaScript build of the same engine
// instead, which gives the same bytes, about 1.8 times slower. The classes are bound once init() resolves.
import { runner } from "./runner.js";
export let Layout, LayoutResult, Options, presetDials, layoutName, presetNames;
let loaded = null;
let loading = null;

/** Which build init() loaded: "wasm" or "js"; null before it resolves. */
export function backend() {
  return loaded;
}

async function load(input) {
  // Probe with the smallest module so only a refusal picks the JS build; a real load error still throws
  let wasm = true;
  try {
    await WebAssembly.instantiate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]));
  } catch {
    wasm = false;
  }
  // Two literal imports, so bundlers see both builds
  const build = wasm ? await import("./wasm.js") : await import("./js/index.js");
  await build.default(input);
  loaded = wasm ? "wasm" : "js";
  ({ Layout, LayoutResult, Options, presetDials, layoutName, presetNames } = build);
}

/** Loads the engine once; later calls return the same promise. */
export default function init(input) {
  loading ??= load(input);
  return loading;
}

// Bound to the classes init() loaded; before init() resolves there is no Options to pass, so it rejects
export const runLayout = runner(() => {
  if (!Layout) throw new Error("kosmeo: await init() before runLayout");
  return Layout;
});
"""
    + IS_KOSMEO_ERROR
)
(pkg / "index.js").write_text(MAIN, encoding="utf-8")
# The "browser" condition's entry: the same, with the WASM build's module as a .wasm file (`asset/`) instead of base64,
# so bundlers emit it as an asset; the JS fallback stays a dynamic import, which they split out. It names index.js's
# declarations itself, as package.json's exports give the two one `types`
BROWSER = (
    "// For bundlers (the package's \"browser\" condition): index.js with the WASM build's module as a .wasm file\n"
    "// (asset/index.js) instead of inlined.\n" + MAIN.replace('await import("./wasm.js")', 'await import("./asset/index.js")')
)
if BROWSER.count("./asset/index.js") != 1:
    sys.exit("build_js.py: the main entry's WASM import changed; update the browser entry")
(pkg / "browser.js").write_text('// @ts-self-types="./index.d.ts"\n' + BROWSER, encoding="utf-8")
(pkg / "index.d.ts").write_text(
    """export { Layout, LayoutResult, Options, presetDials, layoutName, presetNames } from "./kosmeo.js";
/**
 * Loads the engine: the WASM build, or where the page refuses WebAssembly, the plain-JavaScript build of the same
 * engine. Call it once before using the classes; later calls return the same promise.
 */
export default function init(module_or_path?: unknown): Promise<void>;
/** Which build init() loaded: "wasm" or "js"; null before it resolves. */
export function backend(): "wasm" | "js" | null;
"""
    + ERROR_TYPES
    + RUNNER_TYPES,
    encoding="utf-8",
)
size = sum(
    (js / name).stat().st_size
    for name in ["kosmeo.js", "kosmeo_bg.js", "kosmeo_bg.wasm.js"]
)
print(f"  plain-JS build: {size} bytes")
