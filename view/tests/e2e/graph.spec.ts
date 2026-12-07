import { expect, test } from "@playwright/test";

test("the placeholder view draws the demo graph", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("node")).toHaveCount(30, { timeout: 15_000 });
  await expect(page).toHaveScreenshot("placeholder-graph.png");
});
