import { useMutation } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Link } from "@/components/Header";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { agoShort, stampWithZone } from "@/lib/format";
import { SoloHealthToast, useSoloDismiss, useSoloProblems } from "@/components/SoloHealth";
import { DismissButton, Toast, toastClass, useStickyDismiss } from "@/components/Toasts";
import { cn } from "@/lib/utils";
import type { Presence } from "@/types/Presence";
import type { Report } from "@/types/Report";
import type { ReportChange } from "@/types/ReportChange";

/** Re-renders every `ms`, for times that count. */
export function useNow(ms: number): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), ms);
    return () => window.clearInterval(t);
  }, [ms]);
  return now;
}

/** "Updated 2 min ago" and the exact time in the person's zone ("Wed 25 Nov, 12:07pm NZDT"), ticking. */
export function UpdatedAt({ at, stacked }: { at: string; stacked?: boolean }) {
  const now = useNow(15_000);
  return (
    <p className="text-xs leading-snug text-neutral">
      Updated {agoShort(at, now)}
      {stacked ? <br /> : " "}
      <span className="text-neutral/80">{stacked ? stampWithZone(at) : `(${stampWithZone(at)})`}</span>
    </p>
  );
}

/** On screens too narrow for the bar's corner, the "Updated" line sits above the report instead. */
export function ReportMeta({ report }: { report: Report }) {
  return (
    <div className="xl:hidden">
      <UpdatedAt at={report.updated_at} />
    </div>
  );
}

/** While open cards are missing from the report: a toast that stays until the agent adds them, with Threads. */
function MissingToast({ ids, onDismiss }: { ids: number[]; onDismiss: () => void }) {
  const count = ids.length;
  return (
    <div role="status" className={cn(toastClass, "pr-2.5")}>
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 text-ink">
          {count === 1 ? "1 thread isn't in the report yet" : `${count} threads aren't in the report yet`}
        </p>
        <Button size="sm" variant="secondary" className="shrink-0" asChild>
          <Link to="/threads">Threads</Link>
        </Button>
        <DismissButton onClick={onDismiss} />
      </div>
    </div>
  );
}

/** While the person reads: a sticky toast until what's held comes in, saying what waits, with Triage now. */
function HeldToast({ presence, onDismiss }: { presence: Presence; onDismiss: () => void }) {
  // Triage now hides the toast at once, as the deck will once the held items go: no "Triaging" in between. It comes
  // back only if more arrive while it's still holding, or if the deck refused.
  const [hiddenAt, setHiddenAt] = useState<number | null>(null);
  const release = useMutation({
    mutationFn: () => api("/api/presence/release", { method: "POST" }),
    onError: () => setHiddenAt(null),
  });
  if (hiddenAt !== null && presence.held_count <= hiddenAt) return null;
  return (
    <div role="status" className={cn(toastClass, "pr-2.5")}>
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-ink">
            {presence.held_count === 1 ? "1 new item is waiting" : `${presence.held_count} new items are waiting`}
          </p>
          {presence.held && <p className="mt-0.5 text-xs text-neutral">{presence.held}</p>}
        </div>
        <Button
          size="sm"
          variant="secondary"
          className="shrink-0"
          onClick={() => {
            setHiddenAt(presence.held_count);
            release.mutate();
          }}
        >
          Triage now
        </Button>
        <DismissButton onClick={onDismiss} />
      </div>
    </div>
  );
}

type Toast = ReportChange & { shownAt: number };

// Long enough to notice and read while working elsewhere on the page; the ✕ dismisses one sooner.
const TOAST_MS = 60_000;

/** Scroll to the first default naming one of these cards, and ring it briefly. */
function pointAt(cards: number[]) {
  for (const id of cards) {
    const el = document.querySelector<HTMLElement>(`[data-card-ids~="${id}"]`);
    if (!el) continue;
    el.scrollIntoView({ behavior: "smooth", block: "center" });
    el.classList.remove("flash");
    void el.offsetWidth;
    el.classList.add("flash");
    window.setTimeout(() => el.classList.remove("flash"), 2600);
    return;
  }
}

/**
 * Every change to the report while the page is open, as a toast saying what changed, under the sticky toasts (what's
 * failing, what's held, what's missing). Pressing one scrolls to the default it's about. Changes from before the page
 * opened aren't toasted.
 */
export function ReportToasts({ report, presence }: { report: Report; presence: Presence }) {
  const seen = useRef<Set<number> | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  useEffect(() => {
    const ids = report.changes.map((c) => Number(c.id));
    if (seen.current === null) {
      seen.current = new Set(ids);
      return;
    }
    const fresh = report.changes.filter((c) => !seen.current?.has(Number(c.id)));
    if (fresh.length === 0) return;
    for (const c of fresh) seen.current.add(Number(c.id));
    const at = Date.now();
    setToasts((all) => [...all, ...fresh.map((c) => ({ ...c, shownAt: at }))].slice(-4));
  }, [report.changes]);
  useEffect(() => {
    if (toasts.length === 0) return;
    const next = Math.min(...toasts.map((t) => t.shownAt + TOAST_MS)) - Date.now();
    const timer = window.setTimeout(
      () => setToasts((all) => all.filter((t) => t.shownAt + TOAST_MS > Date.now())),
      Math.max(0, next),
    );
    return () => window.clearTimeout(timer);
  }, [toasts]);
  const dismiss = (id: number) => setToasts((all) => all.filter((t) => Number(t.id) !== id));
  const missing = report.cards_not_in_report.length;
  // Quietdeck solo: the runner or its agent failing. Always empty on other decks.
  const solo = useSoloProblems();
  const soloX = useSoloDismiss(solo);
  // More held, or other threads missing, is a new problem: its toast comes back.
  const heldX = useStickyDismiss("held", presence.held_count > 0 ? String(presence.held_count) : null);
  const missingX = useStickyDismiss("missing", missing > 0 ? report.cards_not_in_report.join(",") : null);
  return (
    <Toast>
      {solo.length > 0 && !soloX.hidden && <SoloHealthToast problems={solo} onDismiss={soloX.dismiss} />}
      {presence.held_count > 0 && !heldX.hidden && <HeldToast presence={presence} onDismiss={heldX.dismiss} />}
      {missing > 0 && !missingX.hidden && (
        <MissingToast ids={report.cards_not_in_report} onDismiss={missingX.dismiss} />
      )}
      {toasts.length > 1 && (
        <div className="pointer-events-auto flex justify-end">
          <button
            type="button"
            onClick={() => setToasts([])}
            className="rounded px-1 text-xs text-neutral hover:text-ink"
          >
            Dismiss All
          </button>
        </div>
      )}
      {toasts.map((t) => (
        <div key={String(t.id)} role="status" className={cn(toastClass, "flex items-start gap-2")}>
          <button
            type="button"
            className="min-w-0 flex-1 text-left"
            onClick={() => {
              pointAt(t.cards.map(Number));
              dismiss(Number(t.id));
            }}
          >
            {/* A reply to the person's chat is headed by the agent that wrote the report. */}
            <span className="block text-xs text-neutral">
              {t.reply ? report.posted_by.tab : "Inbox changed"} · {agoShort(t.at)}
            </span>
            <span className="mt-0.5 block text-ink">{t.summary}</span>
          </button>
          <DismissButton onClick={() => dismiss(Number(t.id))} />
        </div>
      ))}
    </Toast>
  );
}
