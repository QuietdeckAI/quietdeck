// The header's screens at a phone's width (sc-11481): the tabs that don't fit fold into a menu at the row's end, so
// every screen can be reached, and the current one always shows, even when it's one of the folded ones.
import { expect, type Page, test } from "@playwright/test";
import { fakeDeck } from "./fakeDeck";

const SCREENS = ["Inbox", "Work", "Status", "Focus", "Drafts", "Sent", "Sessions", "History", "Rules", "Settings"];

test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

const nav = (page: Page) => page.getByRole("navigation", { name: "Screens" });
const more = (page: Page) => nav(page).getByRole("button", { name: /^More screens/ });

async function open(page: Page, path: string) {
  await fakeDeck(page, () => "");
  await page.goto(path);
  await expect(nav(page).getByRole("link", { name: "Inbox" })).toBeVisible();
}

test("every screen is reachable at 390 px, in the row or under More, and nothing sits off the edge", async ({
  page,
}) => {
  await open(page, "/");
  // Nothing scrolls sideways: the row ends inside the header.
  const header = await page.locator("header").boundingBox();
  const row = await nav(page).boundingBox();
  expect(row!.x + row!.width).toBeLessThanOrEqual(header!.x + header!.width);
  const inRow = await nav(page).getByRole("link").allInnerTexts();
  expect(inRow.length).toBeGreaterThan(2);
  expect(inRow.length).toBeLessThan(SCREENS.length);
  await more(page).click();
  const folded = await page.getByRole("menuitem").allInnerTexts();
  expect([...inRow, ...folded].map((t) => t.trim())).toEqual(SCREENS);
  // The menu's items go where the tabs do.
  await page.getByRole("menuitem", { name: "Settings" }).click();
  await expect(page).toHaveURL(/\/settings$/);
});

test("a folded screen that's current names the menu's button, and the menu marks it", async ({ page }) => {
  await open(page, "/settings");
  const button = more(page);
  await expect(button).toHaveAccessibleName("More screens, now on Settings");
  await expect(button).toHaveText("Settings");
  // No tab in the row claims to be current.
  await expect(nav(page).locator('[aria-current="page"]')).toHaveCount(0);
  // By keyboard: open it, and the current screen is marked in the list.
  await button.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: "Settings" })).toHaveAttribute("aria-current", "page");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(button).toBeFocused();
});

test("the row keeps the same tabs, in the same places, on every screen; only the button's name changes", async ({
  page,
}) => {
  const row = async () => {
    const tabs = nav(page).getByRole("link");
    const names = (await tabs.allInnerTexts()).map((t) => t.trim());
    const xs = await tabs.evaluateAll((els) => els.map((e) => Math.round(e.getBoundingClientRect().x)));
    return { names, xs };
  };
  await open(page, "/");
  const inbox = await row();
  await expect(more(page)).toHaveText("More");
  await page.goto("/settings");
  await expect(more(page)).toHaveText("Settings");
  expect(await row()).toEqual(inbox);
});

test("at desktop width every screen is in the row, with no menu", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page, "/");
  await expect(nav(page).getByRole("link")).toHaveText(SCREENS);
  await expect(more(page)).toHaveCount(0);
});
