// The solo setup problems as the Inbox's toast words them (sc-11181): the deck's raw text in, one line and its fix
// out. No page: the mapping is plain TypeScript.
import { expect, test } from "@playwright/test";
import { setupProblem } from "../src/lib/setupProblems";

test("known problems get one line and their fix", () => {
  const oauth = setupProblem(
    "Mail check failing: Personal: gog gmail messages search failed (exit 1): OAuth client credentials missing " +
      "(OAuth client ID JSON).\nDownload from: https://console.cloud.google.com/apis/credentials\nThen run: …",
  );
  expect(oauth.text).toBe("Gmail isn't connected yet.");
  expect(oauth.link?.href).toBe("https://quietdeck.ai/docs/solo/#sign-gog-in-to-your-mail");

  const signedOut = setupProblem(
    "Mail check failing: Personal: gog isn't signed in to sam@example.com any more (or lacks Gmail access): run " +
      "`gog auth add sam@example.com --services gmail` on this machine",
  );
  expect(signedOut).toMatchObject({
    text: "Gmail isn't connected for sam@example.com.",
    command: "gog auth add sam@example.com --services gmail",
  });

  expect(
    setupProblem("Mail check failing: Personal: gog isn't installed or isn't on PATH (set runner.gog.bin …)").text,
  ).toBe("gog isn't installed.");
  expect(
    setupProblem(
      "Agent's last turn failed 1 min ago: claude isn't installed or isn't on PATH (set runner.agent.headless.bin)",
    ).text,
  ).toBe("Claude Code isn't installed.");
  expect(
    setupProblem("Agent's last turn failed 3 min ago: the turn ended in an error: Not logged in · Please run /login"),
  ).toMatchObject({ text: "Claude Code isn't signed in.", command: "claude" });
  expect(setupProblem("Agent's last turn failed 2 min ago: claude exited").text).toBe("The agent's last turn failed.");
  expect(setupProblem("The runner last reported 12 minutes ago")).toMatchObject({
    text: "Quietdeck stopped reading your mail 12 minutes ago.",
    command: "quietdeck-solo status",
  });
  expect(setupProblem("Mail last read 20 minutes ago").text).toBe("Mail hasn't been read for 20 minutes.");
});

test("an unknown problem falls back to its first line, trimmed", () => {
  expect(setupProblem("  Lease filters: no leases authority found\nmore detail  ").text).toBe(
    "Lease filters: no leases authority found",
  );
  expect(setupProblem("x".repeat(200)).text).toHaveLength(120);
});
