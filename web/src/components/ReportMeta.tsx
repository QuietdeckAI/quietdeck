import { useMutation, useQueryClient } from "@tanstack/react-query";
import { X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Link } from "@/components/Header";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { agoShort, stampWithZone } from "@/lib/format";
import { SoloHealthToast, useSoloProblems } from "@/components/SoloHealth";
import { dismissNote, useNotes } from "@/lib/notes";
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

/**
 * While the person reads: a toast that stays in the top right until what's held comes in, saying what waits, with
 * Triage now.
 */
/**
 * While open cards are missing from the report: a toast that stays until the agent adds them, with Threads. On Work,
 * also Dismiss, which sets them aside without acting on them (the agent that posted each hears so); not on the Inbox,
 * where it would drop mail without archiving it.
 */
function MissingToast({ ids, work }: { ids: number[]; work: boolean }) {
  const count = ids.length;
  const qc = useQueryClient();
  const dismiss = useMutation({
    mutationFn: () => Promise.all(ids.map((id) => api(`/api/cards/${id}/dismiss`, { method: "POST" }))),
    onSettled: () => qc.invalidateQueries({ queryKey: ["inbox"] }),
  });
  return (
    <div
      role="status"
      className="toast-in pointer-events-auto rounded-lg border border-rule-strong bg-paper-3 py-2.5 pr-2.5 pl-3.5 text-sm shadow-lg shadow-black/30"
    >
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 text-ink">
          {work
            ? count === 1
              ? "1 proposal isn't on the page yet"
              : `${count} proposals aren't on the page yet`
            : count === 1
              ? "1 thread isn't in the report yet"
              : `${count} threads aren't in the report yet`}
        </p>
        {work && (
          <Button
            size="sm"
            variant="quiet"
            className="shrink-0"
            disabled={dismiss.isPending}
            onClick={() => dismiss.mutate()}
          >
            Dismiss
          </Button>
        )}
        <Button size="sm" variant="secondary" className="shrink-0" asChild>
          <Link to="/threads">Threads</Link>
        </Button>
      </div>
      {dismiss.isError && <p className="mt-1.5 text-xs text-danger">{dismiss.error.message}</p>}
    </div>
  );
}

function HeldToast({ presence }: { presence: Presence }) {
  // Triage now hides the toast at once, as the deck will once the held items go: no "Triaging" in between. It comes
  // back only if more arrive while it's still holding, or if the deck refused.
  const [hiddenAt, setHiddenAt] = useState<number | null>(null);
  const release = useMutation({
    mutationFn: () => api("/api/presence/release", { method: "POST" }),
    onError: () => setHiddenAt(null),
  });
  if (hiddenAt !== null && presence.held_count <= hiddenAt) return null;
  return (
    <div
      role="status"
      className="toast-in pointer-events-auto rounded-lg border border-rule-strong bg-paper-3 py-2.5 pr-2.5 pl-3.5 text-sm shadow-lg shadow-black/30"
    >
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
 * Every change to the report while the page is open, as a toast in the bottom right saying what changed. Pressing
 * one scrolls to the default it's about. Changes from before the page opened aren't toasted.
 */
// The toasts sit 16px below the 57px header, the same as their 16px right margin (right-4): top-[73px].
export function ReportToasts({
  report,
  presence,
  work = false,
}: {
  report: Report;
  presence: Presence;
  work?: boolean;
}) {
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
  const notes = useNotes();
  const held = presence.held_count > 0;
  const missing = report.cards_not_in_report.length;
  // Quietdeck solo: the runner or its agent failing. Always empty on other decks.
  const solo = useSoloProblems();
  const failing = solo.length > 0;
  // How many toasts stay put in the top right; on a phone the change toasts go below them.
  const sticky = (failing ? 1 : 0) + (held ? 1 : 0) + (missing > 0 ? 1 : 0);
  return (
    <>
      {(failing || held || missing > 0) && (
        <div className="pointer-events-none fixed top-[73px] right-4 z-30 flex w-[min(24rem,calc(100vw-2rem))] flex-col gap-2">
          {failing && <SoloHealthToast problems={solo} />}
          {held && <HeldToast presence={presence} />}
          {missing > 0 && <MissingToast ids={report.cards_not_in_report} work={work} />}
        </div>
      )}
      {(toasts.length > 0 || notes.length > 0) && (
        <ol
          aria-live="polite"
          className={
            // Above the chat bar on a wide screen; under the header on a phone (below the waiting toast), where the bar is
            // taller.
            "pointer-events-none fixed right-4 z-30 flex w-[min(24rem,calc(100vw-2rem))] flex-col gap-2 " +
            (sticky === 0
              ? "top-[73px] "
              : sticky === 1
                ? "top-[169px] "
                : sticky === 2
                  ? "top-[265px] "
                  : "top-[361px] ") +
            "sm:top-auto sm:bottom-24"
          }
        >
          {toasts.length > 1 && (
            <li className="pointer-events-auto flex justify-end">
              <button
                type="button"
                onClick={() => setToasts([])}
                className="rounded px-1 text-xs text-neutral hover:text-ink"
              >
                Dismiss All
              </button>
            </li>
          )}
          {notes.map((n) => (
            <li
              key={`n${n.id}`}
              role={n.error ? "alert" : "status"}
              className="toast-in pointer-events-auto flex items-start gap-2 rounded-lg border border-rule-strong bg-paper-3 py-2.5 pr-2 pl-3.5 text-sm shadow-lg shadow-black/30"
            >
              <span className={cn("min-w-0 flex-1 py-1", n.error ? "text-danger" : "text-ink")}>{n.text}</span>
              <button
                type="button"
                aria-label="Dismiss"
                onClick={() => dismissNote(n.id)}
                className="rounded p-1 text-neutral hover:text-ink"
              >
                <X className="size-4" aria-hidden />
              </button>
            </li>
          ))}
          {toasts.map((t) => (
            <li
              key={String(t.id)}
              className="toast-in pointer-events-auto flex items-start gap-2 rounded-lg border border-rule-strong bg-paper-3 py-2.5 pr-2 pl-3.5 text-sm shadow-lg shadow-black/30"
            >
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
              <button
                type="button"
                aria-label="Dismiss"
                onClick={() => dismiss(Number(t.id))}
                className="rounded p-1 text-neutral hover:text-ink"
              >
                <X className="size-4" aria-hidden />
              </button>
            </li>
          ))}
        </ol>
      )}
    </>
  );
}
