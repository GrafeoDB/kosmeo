/** The module the linter loads for a request: typescript and its subpaths come from the TypeScript 6 package. */
export function resolveTypescript(request: string): string {
  if (request === "typescript") return "@typescript/typescript6";
  if (request.startsWith("typescript/")) return `@typescript/typescript6/${request.slice("typescript/".length)}`;
  return request;
}
