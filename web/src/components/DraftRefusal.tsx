import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { notify } from "@/lib/notes";
import { Button } from "@/components/ui/button";
import type { Card } from "@/types/Card";

/** How a close Fleetlayer refused over an unsent draft begins (`DRAFT_REFUSED` in quietdeck-types). */
const DRAFT_REFUSED = "unsent draft: ";

/** A card's close that failed because the session has text typed in its input line and not sent. */
export interface RefusedClose {
  card: Card;
  /** `tab@node`, or the session's ID when the action pinned one. */
  session: string;
  address: string;
  /** Fleetlayer's words, which quote the draft. */
  words: string;
}

/** The close among a card's failed actions that Fleetlayer refused over a draft, if there is one. */
export function refusedClose(card: Card): RefusedClose | undefined {
  if (card.state !== "failed") return undefined;
  for (const r of card.action_records) {
    if (r.status !== "failed" || !r.error?.startsWith(DRAFT_REFUSED)) continue;
    const a = r.action;
    if (a.type !== "session" || a.op !== "close") continue;
    const address = `${a.to.tab}@${a.to.node}`;
    return { card, session: a.to.session_id ?? address, address, words: r.error.slice(DRAFT_REFUSED.length) };
  }
  return undefined;
}

/**
 * A close that waits on the person: the session has an unsent draft, which the runner and the overseer never discard.
 * Close anyway closes it and loses the draft (the card then resolves, since its session has ended); Keep it open
 * dismisses the card and leaves the session as it is.
 */
export function DraftRefusal({ refused }: { refused: RefusedClose }) {
  const qc = useQueryClient();
  const done = () => {
    void qc.invalidateQueries({ queryKey: ["inbox"] });
    void qc.invalidateQueries({ queryKey: ["work"] });
    void qc.invalidateQueries({ queryKey: ["sessions"] });
  };
  const close = useMutation({
    mutationFn: () =>
      api("/api/sessions/close", { method: "POST", body: { session: refused.session, discard_draft: true } }),
    onSuccess: () => {
      notify(`Closed ${refused.address}; its draft is gone.`, { ms: 4000 });
      done();
    },
    onError: (e) => notify(`Not closed: ${e.message}`, { error: true, ms: 30_000 }),
  });
  const keep = useMutation({
    mutationFn: () => api(`/api/cards/${refused.card.id}/dismiss`, { method: "POST" }),
    onSuccess: done,
    onError: (e) => notify(`Couldn't do that: ${e.message}`, { error: true, ms: 30_000 }),
  });
  return (
    <span className="mt-1.5 mb-0.5 block rounded-md border border-busy/50 bg-paper px-3 py-2 text-sm">
      <span className="block text-ink">
        <span className="font-medium">{refused.address} has an unsent draft,</span> so it wasn't closed.
      </span>
      <span className="mt-0.5 block text-muted [overflow-wrap:anywhere]">{refused.words}</span>
      <span className="mt-2 flex flex-wrap gap-2">
        <Button
          size="sm"
          variant="danger"
          loading={close.isPending}
          disabled={keep.isPending}
          onClick={() => close.mutate()}
        >
          Close anyway (discard the draft)
        </Button>
        <Button size="sm" loading={keep.isPending} disabled={close.isPending} onClick={() => keep.mutate()}>
          Keep it open
        </Button>
      </span>
    </span>
  );
}
