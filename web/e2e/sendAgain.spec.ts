// A message of his that hasn't reached its agent (sc-11156): the thread says so plainly, Send again tries at once,
// and the line turns to "… has read it" once the agent has it. Once the deck stops trying (the agent was told, or a day
// passed), the line says that instead (sc-11569). The API is answered here, as in screens.spec.ts.
import { expect, type Page, test } from "@playwright/test";
import * as f from "./screens.fixtures";
import type { AnswerDelivery } from "../src/types/AnswerDelivery";
import type { Inbox } from "../src/types/Inbox";

type Deck = { picked_up: boolean; delivery?: AnswerDelivery; sendAgain: number };

/** The Inbox, with one message of his on the coffee default; `picked_up` says whether triage has it. */
function inboxWith({ picked_up, delivery }: Deck): Inbox {
  const report = f.inboxDoc.report;
  if (!report) throw new Error("the fixture Inbox has a report");
  const answer = {
    id: 41,
    report_version: report.version,
    control: "cards:c_101",
    kind: "change" as const,
    about: "Reply that Thursday at 10 works",
    value: "Make it 11 instead",
    answered_at: new Date(f.NOW - 120_000).toISOString(),
    picked_up,
    delivery: picked_up ? undefined : delivery,
  };
  return { ...f.inboxDoc, report: { ...report, answers: [answer] } };
}

async function fakeDeck(page: Page, state: Deck) {
  await page.route("**/api/**", (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === "/api/report/answers/41/send-again") {
      state.sendAgain += 1;
      state.picked_up = true;
      return route.fulfill({ json: "socket" });
    }
    const json: Record<string, unknown> = {
      "/api/auth/state": f.auth,
      "/api/info": f.info,
      "/api/settings": f.settings,
      "/api/documents": f.documents,
      "/api/mail/badges": f.badges,
      "/api/inbox": inboxWith(state),
      "/api/sessions": f.runningSessions,
    };
    if (url.pathname === "/api/events") {
      return route.fulfill({ status: 200, contentType: "text/event-stream", body: ": quiet\n\n" });
    }
    return route.fulfill({ json: json[url.pathname] ?? [] });
  });
}

const shots = process.env.SEND_AGAIN_SHOTS;
const sizes = { 1440: { width: 1440, height: 900 }, 390: { width: 390, height: 844 } };

for (const [width, viewport] of Object.entries(sizes)) {
  test(`an undelivered message offers Send again, ${width}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.clock.setFixedTime(f.NOW);
    await page.addInitScript(() => localStorage.setItem("quietdeck.theme", "light"));
    const state: Deck = { picked_up: false, delivery: "retrying", sendAgain: 0 };
    await fakeDeck(page, state);
    await page.goto("/");
    await page.getByRole("button", { name: "Conversation: Reply that Thursday at 10 works" }).click();
    const line = page.getByText("Not delivered yet, trying again…");
    await expect(line).toBeVisible();
    if (shots)
      await page.screenshot({ animations: "disabled", caret: "hide", path: `${shots}/after-${width}-light.png` });
    await page.getByRole("button", { name: "Send again" }).click();
    await expect.poll(() => state.sendAgain).toBe(1);
    await expect(page.getByText("triage has read it.")).toBeVisible();
    await expect(line).toBeHidden();
  });
}

const lines: [AnswerDelivery, string][] = [
  ["told", "Delivered to triage, not read yet."],
  ["gave_up", "Not delivered. Stopped trying after a day."],
];

for (const [delivery, text] of lines) {
  test(`once the deck stops trying, the line says why: ${delivery}`, async ({ page }) => {
    await page.clock.setFixedTime(f.NOW);
    await fakeDeck(page, { picked_up: false, delivery, sendAgain: 0 });
    await page.goto("/");
    await page.getByRole("button", { name: "Conversation: Reply that Thursday at 10 works" }).click();
    await expect(page.getByText(text)).toBeVisible();
    await expect(page.getByText("trying again")).toBeHidden();
    await expect(page.getByRole("button", { name: "Send again" })).toBeVisible();
  });
}
