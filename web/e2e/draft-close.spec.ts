// A close the runner couldn't do because the session has an unsent draft (sc-9342): Work shows the draft and offers
// "Close anyway (discard the draft)", which is the only way the deck sends discard_draft. Answers the API itself, like
// the screens spec, so it needs no real deck.
import { expect, test } from "@playwright/test";
import type { Card } from "../src/types/Card";
import type { Inbox } from "../src/types/Inbox";
import * as f from "./screens.fixtures";

const words = 'search@agents has text typed in its input line that isn\'t sent: "and then ship it"';
const failed: Card = {
  ...f.workCard,
  state: "failed",
  action_records: [
    {
      id: 1,
      card_id: f.workCard.id,
      card_version: f.workCard.version,
      seq: 0,
      action: f.workCard.actions[0],
      status: "failed",
      run_by: null,
      outcome: null,
      error: `unsent draft: ${words}`,
      started_at: null,
      finished_at: null,
    },
  ],
};
const work: Inbox = { ...f.workDoc, actions: [failed] };

test("a close refused over an unsent draft offers Close anyway, which alone discards it", async ({ page }) => {
  const closes: unknown[] = [];
  await page.route("**/api/**", async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === "/api/sessions/close") {
      closes.push(route.request().postDataJSON());
      return route.fulfill({ json: {} });
    }
    if (url.pathname === "/api/events") {
      return route.fulfill({ status: 200, contentType: "text/event-stream", body: ": quiet\n\n" });
    }
    const json: Record<string, unknown> = {
      "/api/auth/state": f.auth,
      "/api/info": f.info,
      "/api/settings": f.settings,
      "/api/documents": f.documents,
      "/api/mail/badges": f.badges,
      "/api/inbox": work,
      "/api/sessions": f.sessions,
    };
    return route.fulfill({ json: json[url.pathname] ?? [] });
  });
  await page.goto("/work");
  await expect(page.getByText("search@agents has an unsent draft,")).toBeVisible();
  await expect(page.getByText('"and then ship it"').first()).toBeVisible();
  expect(closes).toEqual([]);
  await page.getByRole("button", { name: "Close anyway (discard the draft)" }).click();
  await expect.poll(() => closes).toEqual([{ session: "search@agents", discard_draft: true }]);
});
