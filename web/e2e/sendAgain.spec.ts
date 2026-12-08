// A message of his that hasn't reached its agent (sc-11156): the thread says so plainly, Send again tries at once,
// and the line turns to "Sent to …" once the agent has it. The API is answered here, as in screens.spec.ts.
import { expect, type Page, test } from "@playwright/test";
import * as f from "./screens.fixtures";
import type { Inbox } from "../src/types/Inbox";

/** The Inbox, with one message of his on the coffee default; `picked_up` says whether triage has it. */
function inboxWith(picked_up: boolean): Inbox {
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
  };
  return { ...f.inboxDoc, report: { ...report, answers: [answer] } };
}

async function fakeDeck(page: Page, state: { picked_up: boolean; sendAgain: number }) {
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
      "/api/inbox": inboxWith(state.picked_up),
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
    const state = { picked_up: false, sendAgain: 0 };
    await fakeDeck(page, state);
    await page.goto("/");
    await page.getByRole("button", { name: "Conversation: Reply that Thursday at 10 works" }).click();
    const line = page.getByText("Not delivered yet, trying again…");
    await expect(line).toBeVisible();
    if (shots)
      await page.screenshot({ animations: "disabled", caret: "hide", path: `${shots}/after-${width}-light.png` });
    await page.getByRole("button", { name: "Send again" }).click();
    await expect.poll(() => state.sendAgain).toBe(1);
    await expect(page.getByText("Sent to triage.")).toBeVisible();
    await expect(line).toBeHidden();
  });
}
