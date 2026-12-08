// Screenshots of the deck's main screens for VisualCI (visualci.yml): each screen in light and dark, at desktop and
// phone width, written to web/screenshots/web/<screen>/<width>-<theme>.png: the names quietdeck.ai's /screenshots
// gallery pairs by (visualci.yml, `gallery:`). The API is answered here from a made-up fleet (screens.fixtures.ts) at
// a fixed time, so only a change to the app changes a picture. Nothing is compared here: VisualCI compares the uploads
// and the agent reviews them (AGENTS.md, "VisualCI").
import { type Page, test } from "@playwright/test";
import * as f from "./screens.fixtures";

const screens: Record<string, string> = {
  inbox: "/",
  // The Inbox before its first report, and with the sample mail it offers loaded (sc-11177).
  "first-run": "/",
  samples: "/",
  // The Inbox on a solo deck with a setup problem: one sticky toast, and a chat box that can't message (sc-11181).
  setup: "/",
  work: "/work",
  status: "/status",
  sessions: "/sessions",
};

/** Answers every API call from the fixtures; anything they don't cover is an empty success. `screen` names the shot
 * being taken, for the Inbox's other states. */
async function fakeDeck(page: Page, screen: () => string) {
  await page.route("**/api/**", (route) => {
    const url = new URL(route.request().url());
    const doc = url.searchParams.get("doc");
    const setup = screen() === "setup";
    const json: Record<string, unknown> = {
      "/api/auth/state": f.auth,
      "/api/info": setup ? f.soloInfo : f.info,
      "/api/solo/health": f.soloHealth,
      "/api/settings": f.settings,
      "/api/documents": f.documents,
      "/api/mail/badges": f.badges,
      "/api/inbox":
        doc === "work" ? f.workDoc : ({ "first-run": f.firstRunDoc, samples: f.samplesDoc }[screen()] ?? f.inboxDoc),
      "/api/board": f.board,
      "/api/sessions": screen() === "sessions" ? f.sessions : setup ? [] : f.runningSessions,
    };
    if (url.pathname === "/api/events") {
      return route.fulfill({ status: 200, contentType: "text/event-stream", body: ": quiet\n\n" });
    }
    return route.fulfill({ json: json[url.pathname] ?? [] });
  });
}

const sizes = {
  desktop: { viewport: { width: 1440, height: 900 }, isMobile: false, hasTouch: false },
  phone: { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true },
};

for (const [size, device] of Object.entries(sizes)) {
  test.describe(size, () => {
    test.use({ ...device, deviceScaleFactor: 1, timezoneId: "UTC", locale: "en-US" });
    for (const theme of ["light", "dark"] as const) {
      test(`screens, ${theme}, ${size}`, async ({ page }) => {
        await page.clock.setFixedTime(f.NOW);
        await page.addInitScript((t) => localStorage.setItem("quietdeck.theme", t), theme);
        let shot = "";
        await fakeDeck(page, () => shot);
        for (const [name, path] of Object.entries(screens)) {
          shot = name;
          await page.setViewportSize(device.viewport);
          await page.goto(path);
          await page.waitForLoadState("networkidle");
          await page.evaluate(() => document.fonts.ready);
          // The whole page in one window, so the bars fixed to its bottom sit at the bottom. (A full-page shot
          // leaves them where the first screen ends, and on a phone it's as wide as the tab strip's scroll.)
          const height = await page.evaluate(() => document.documentElement.scrollHeight);
          await page.setViewportSize({ ...device.viewport, height: Math.max(height, device.viewport.height) });
          await page.screenshot({
            path: `screenshots/web/${name}/${device.viewport.width}-${theme}.png`,
            animations: "disabled",
            caret: "hide",
          });
        }
      });
    }
  });
}
