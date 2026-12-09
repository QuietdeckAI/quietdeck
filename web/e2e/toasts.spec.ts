// Where toasts sit (sc-11559): one stack at the reading column's top right, under the header, on every screen. At
// 1440 that's beside the report rather than at the window's edge; at 390 the column is the screen.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { fakeDeck } from "./fakeDeck";
import * as f from "./screens.fixtures";

/** The reading column's content box: the screen's `main`, less its 16px padding. */
async function column(page: Page) {
  const main = await page.locator("main").first().boundingBox();
  if (!main) throw new Error("no main");
  return { left: main.x + 16, right: main.x + main.width - 16 };
}

/** A toast's box once it has finished rising in. */
async function settled(toast: Locator) {
  await toast.evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
  const box = await toast.boundingBox();
  if (!box) throw new Error("no toast");
  return box;
}

for (const width of [1440, 390]) {
  test(`toasts sit at the column's top right at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.clock.setFixedTime(f.NOW);
    // The solo deck with a setup problem: a sticky toast on the Inbox.
    let screen = "setup";
    await fakeDeck(page, () => screen);
    await page.goto("/");
    const sticky = page.getByRole("alert").filter({ hasText: "Details" });
    await expect(sticky).toBeVisible();
    const col = await column(page);
    const header = await page.locator("header").boundingBox();
    const box = await settled(sticky);
    if (!header) throw new Error("no header");
    expect(box.x + box.width).toBeCloseTo(col.right, 0);
    expect(box.x).toBeGreaterThanOrEqual(col.left - 0.5);
    expect(box.y).toBeCloseTo(header.y + header.height + 16, 0);
    expect(box.x + box.width).toBeLessThanOrEqual(width);
    if (width === 1440) expect(col.right).toBe(1088);
    // On a phone it spans the column, 16px in from each edge.
    if (width === 390) {
      expect(box.x).toBeCloseTo(16, 0);
      expect(box.x + box.width).toBeCloseTo(374, 0);
    }

    // A timed toast from elsewhere (a session's Park that fails, on Work) goes in the same place.
    screen = "work";
    await page.route("**/api/session-marks", (route) => route.fulfill({ status: 500, body: "deck is down" }));
    await page.goto("/work");
    await page.locator('[aria-label^="The session "]').first().click();
    await page.getByRole("menuitem", { name: "Park" }).click();
    const note = page.getByRole("alert").filter({ hasText: "Couldn't do that" });
    await expect(note).toBeVisible();
    const noteBox = await settled(note);
    const workCol = await column(page);
    expect(noteBox.x + noteBox.width).toBeCloseTo(workCol.right, 0);
    expect(noteBox.y).toBeLessThan(844 / 2);
    expect(noteBox.x).toBeGreaterThanOrEqual(0);
  });
}

test("a sticky toast's × hides it until the page reloads", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.clock.setFixedTime(f.NOW);
  await fakeDeck(page, () => "setup");
  await page.goto("/");
  const sticky = page.getByRole("alert").filter({ hasText: "Details" });
  await expect(sticky).toBeVisible();
  await sticky.getByRole("button", { name: "Dismiss" }).click();
  await expect(sticky).toBeHidden();
  await page.reload();
  await expect(sticky).toBeVisible();
});
