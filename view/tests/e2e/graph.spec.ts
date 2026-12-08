import { expect, test } from "@playwright/test";

test("the demo lays its graph out and draws it", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: 30_000 });
  await expect(page.locator(".gu-graph canvas").first()).toBeVisible();
});
