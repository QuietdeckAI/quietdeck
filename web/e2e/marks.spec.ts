// Which mark a default and a Focus item get for each way their cards were resolved (sc-11157): the green check only
// for cards the deck carried out, the neutral "Closed" mark for the rest. No page: the rules are plain TypeScript.
import { expect, test } from "@playwright/test";
import { allResolved, defaultMark, itemStatus } from "../src/lib/marks";
import type { Card } from "../src/types/Card";

const byId = (states: Record<number, string>) =>
  new Map(Object.entries(states).map(([id, state]) => [Number(id), { id: Number(id), state } as unknown as Card]));
const set = (...ids: number[]) => new Set(ids);

test("a default gets the check only when the deck carried out every one of its cards", () => {
  // Waiting for him, or approved and still in the undo window: nothing.
  expect(defaultMark([1], byId({ 1: "open" }))).toBe(null);
  expect(defaultMark([1], byId({ 1: "open" }), set(1))).toBe(null);
  // Approved here and being carried out: the spinner.
  expect(defaultMark([1], byId({ 1: "executing" }), set(1))).toBe("working");
  expect(defaultMark([1], byId({ 1: "handed_off" }), set(1))).toBe("working");
  // Carried out (gone from the list, in finished_cards): the check, here or on any other device.
  expect(defaultMark([1], byId({}), set(1), set(1))).toBe("done");
  expect(defaultMark([1], byId({}), undefined, set(1))).toBe("done");
  // A failure wins over everything.
  expect(defaultMark([1, 2], byId({ 1: "failed" }), set(1, 2), set(2))).toBe("failed");
});

test("cards resolved without being carried out get the neutral mark, never the check", () => {
  // Archived in Gmail (by him, or found so by the agent): gone from the list, and closed.
  expect(defaultMark([1], byId({}), undefined, set(), set(1))).toBe("closed");
  // Answered in Gmail, dismissed, or a close card whose session had ended: handled elsewhere, closed.
  expect(defaultMark([1], byId({ 1: "handled_elsewhere" }), undefined, set(), set(1))).toBe("closed");
  // Approve All only marked a handled-elsewhere line seen: this browser approved it, but the deck says closed.
  expect(defaultMark([1], byId({ 1: "handled_elsewhere" }), set(1), set(), set(1))).toBe("closed");
  // Before sc-11157 a card gone from the list after this browser approved it counted as done. Now the deck decides:
  // gone but neither finished nor closed (left for later) is no mark at all.
  expect(defaultMark([1], byId({}), set(1))).toBe(null);
  // One carried out and one closed: closed, since not all of it was done here.
  expect(defaultMark([1, 2], byId({}), set(1), set(1), set(2))).toBe("closed");
});

test("a card shared with another default doesn't check this one while its own other cards wait", () => {
  // Default A names c_1; default B names c_1 and c_2. A was approved and c_1 is done; c_2 still waits.
  const cards = byId({ 2: "open" });
  expect(defaultMark([1], cards, set(1), set(1))).toBe("done");
  expect(defaultMark([1, 2], cards, set(1), set(1))).toBe(null);
});

test("the Archive part leaves once every card is resolved, either way", () => {
  expect(allResolved([], set(), set())).toBe(false);
  expect(allResolved([1, 2], set(1), set(2))).toBe(true);
  expect(allResolved([1, 2], set(1), set())).toBe(false);
});

test("a Focus item is done only when carried out, and closed items leave its lists", () => {
  const none = () => false;
  const item = { cards: [1], asks: [] };
  expect(itemStatus(item, byId({ 1: "open" }), none, set(), set(), set())).toBe("needs");
  expect(itemStatus(item, byId({ 1: "open" }), none, set(1), set(), set())).toBe("working");
  expect(itemStatus(item, byId({ 1: "executing" }), none, set(), set(), set())).toBe("working");
  expect(itemStatus(item, byId({}), none, set(), set(1), set())).toBe("done");
  expect(itemStatus(item, byId({}), none, set(), set(), set(1))).toBe("closed");
  expect(itemStatus(item, byId({ 1: "handled_elsewhere" }), none, set(), set(), set(1))).toBe("closed");
  // Left for later, or gone without the deck saying how: not done.
  expect(itemStatus(item, byId({ 1: "later" }), none, set(), set(), set())).toBe("closed");
  expect(itemStatus(item, byId({}), none, set(), set(), set())).toBe("closed");
  // A question still open needs him, whatever the cards did.
  expect(itemStatus({ cards: [1], asks: ["q"] }, byId({}), none, set(), set(1), set())).toBe("needs");
  expect(itemStatus({ cards: [], asks: ["q"] }, byId({}), () => true, set(), set(), set())).toBe("done");
});
