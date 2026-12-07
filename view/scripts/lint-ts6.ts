// typescript-eslint supports the TypeScript 6 compiler API only. The project compiles with TypeScript 7,
// so the linter is pointed at the side-by-side TypeScript 6 package instead, subpaths included. Imported first by
// eslint.config.ts, so it runs before typescript-eslint requires the compiler.
import Module from "node:module";
import { resolveTypescript } from "./lint-ts6-resolve.ts";

type Resolve = (this: unknown, request: string, ...rest: unknown[]) => string;
const loader = Module as unknown as { _resolveFilename: Resolve };
const resolve = loader._resolveFilename;
loader._resolveFilename = function (request, ...rest) {
  return resolve.call(this, resolveTypescript(request), ...rest);
};
