// The made-up fleet (screens.fixtures.ts) answering the deck's API, for the specs that need no real deck.
import type { Page } from "@playwright/test";
import * as f from "./screens.fixtures";

/** Answers every API call from the fixtures; anything they don't cover is an empty success. `screen` names the shot
 * being taken, for the Inbox's other states. */
export async function fakeDeck(page: Page, screen: () => string) {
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
      "/api/history": f.history,
      "/api/rules": f.rulesView,
      "/api/reading-rules": f.readingRules,
      "/api/watches": f.watches,
      "/api/pings": f.pings,
      "/api/sessions": screen() === "sessions" ? f.sessions : setup ? [] : f.runningSessions,
    };
    if (url.pathname === "/api/events") {
      return route.fulfill({ status: 200, contentType: "text/event-stream", body: ": quiet\n\n" });
    }
    return route.fulfill({ json: json[url.pathname] ?? [] });
  });
}
