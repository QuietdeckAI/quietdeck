// Which mark an item's cards earn (sc-11157). A green check means Quietdeck carried them out, so it comes only from
// the deck's `finished_cards`: approved, and every action finished. Cards resolved another way (archived or answered
// in Gmail, dismissed, a close card whose session had already ended) are in `closed_cards` and get the neutral
// "Closed" mark. Nathan, 29 Nov 2026, on c_468: "Why does this already have a green check on it?"
import type { Card } from "@/types/Card";

/** Left of a default's text: red if an action failed, the check, the neutral mark, a spinner, or nothing. */
export type DefaultMark = "failed" | "done" | "closed" | "working" | null;

const WORKING = new Set(["approved", "executing", "handed_off", "revising"]);

/**
 * A default's mark from its own cards, every one of them: a card it shares with another default that was approved
 * and done doesn't check this one while its other cards wait. A spinner only for cards approved here (`approved`)
 * once the undo window is over.
 */
export function defaultMark(
  ids: number[],
  byId: Map<number, Card>,
  approved?: Set<number>,
  finished?: Set<number>,
  closed?: Set<number>,
): DefaultMark {
  if (ids.length === 0) return null;
  // A failed action stays marked, whether or not it came from the last Approve All, until it's retried or handled.
  if (ids.some((id) => byId.get(id)?.state === "failed")) return "failed";
  if (ids.every((id) => finished?.has(id))) return "done";
  if (ids.every((id) => finished?.has(id) || closed?.has(id))) return "closed";
  const mine = ids.filter((id) => approved?.has(id));
  return mine.some((id) => WORKING.has(byId.get(id)?.state ?? "")) ? "working" : null;
}

/** Every one of these cards is resolved, carried out or closed: an Archive part with them leaves the page. */
export function allResolved(ids: number[], finished?: Set<number>, closed?: Set<number>): boolean {
  return ids.length > 0 && ids.every((id) => finished?.has(id) || closed?.has(id));
}

/** Where a Focus item stands. "closed" items were resolved without being carried out: they leave Focus's lists. */
export type ItemStatus = "needs" | "working" | "done" | "closed";

/**
 * A Focus item's status: needs you while a question is unanswered or a card is open, in progress while a card is
 * being carried out (or `approved` here a moment ago), done only once every card was carried out, and closed once
 * everything is resolved some other way (or left for later).
 */
export function itemStatus(
  item: { cards: number[]; asks: string[] },
  byId: Map<number, Card>,
  answered: (ask: string) => boolean,
  approved: Set<number>,
  finished: Set<number>,
  closed: Set<number>,
): ItemStatus {
  const openAsk = item.asks.some((a) => !answered(a));
  // A card that's left the Inbox's list without being finished or closed (left for later, a rule's still running)
  // isn't known to be done.
  const states = item.cards.map((id) =>
    finished.has(id) ? "done" : closed.has(id) ? "closed" : (byId.get(id)?.state ?? "gone"),
  );
  if (openAsk || states.some((s) => s === "open" || s === "failed")) {
    // Approved here a moment ago, before the deck's answer: already on its way.
    if (!openAsk && item.cards.every((id) => approved.has(id))) return "working";
    return "needs";
  }
  if (item.cards.length === 0 && item.asks.length === 0) return "needs";
  if (states.some((s) => WORKING.has(s))) return "working";
  return states.every((s) => s === "done") ? "done" : "closed";
}
