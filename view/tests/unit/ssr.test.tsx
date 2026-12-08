// @vitest-environment node
import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { CategoryProvider, LabelStylePopover, ThemeProvider } from "../../src/index.js";

describe("server rendering", () => {
  it("an open style popover renders nothing on the server instead of throwing", () => {
    expect(typeof document).toBe("undefined");
    const html = renderToString(
      <ThemeProvider>
        <CategoryProvider>
          <LabelStylePopover category="Person" onClose={() => {}} />
        </CategoryProvider>
      </ThemeProvider>,
    );
    expect(html).not.toContain("Style of Person");
  });
});
