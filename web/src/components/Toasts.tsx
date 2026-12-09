import { X } from "lucide-react";
import { type ReactNode, useEffect, useReducer, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { dismissNote, useNotes } from "@/lib/notes";
import { cn } from "@/lib/utils";

/** One toast's frame, the same for every kind: sticky, timed, a change to the report, Focus's "Approved". */
export const toastClass =
  "toast-in pointer-events-auto rounded-lg border border-rule-strong bg-paper-3 py-2.5 pr-2 pl-3.5 text-sm shadow-lg " +
  "shadow-black/30";

let slot: HTMLElement | null = null;
const listeners = new Set<() => void>();

function setSlot(el: HTMLElement | null) {
  if (el === slot) return;
  slot = el;
  for (const l of listeners) l();
}

function useSlot(): HTMLElement | null {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => slot,
  );
}

/**
 * Every toast on every screen, in one stack at the top right of the reading column (`max-w-3xl`, the column the
 * Inbox's report and most screens use), 16px under the header. On a wide screen that's beside what it's about rather
 * than at the window's edge; on a phone the column is the screen. A screen's own toasts (`<Toast>`) come first, the
 * sticky ones at the top, then the `notify` notes.
 */
export function Toasts() {
  const notes = useNotes();
  return (
    // The header is 57px tall (h-14 and its border): top-[73px] leaves the same 16px as the column's right padding.
    <div className="pointer-events-none fixed inset-x-0 top-[73px] z-30">
      <div className="mx-auto flex max-w-3xl justify-end px-4">
        <div className="flex w-full max-w-sm flex-col gap-2">
          <div ref={setSlot} className="contents" />
          {notes.map((n) => (
            <div key={n.id} role={n.error ? "alert" : "status"} className={cn(toastClass, "flex items-start gap-2")}>
              <span className={cn("min-w-0 flex-1 py-1", n.error ? "text-danger" : "text-ink")}>{n.text}</span>
              <DismissButton onClick={() => dismissNote(n.id)} />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

/** Puts a screen's toasts into the one stack. */
export function Toast({ children }: { children: ReactNode }) {
  const el = useSlot();
  return el ? createPortal(children, el) : null;
}

// The sticky toast each kind (a setup problem, held mail, missing threads) last dismissed, by its problem's key. Kept
// for this page load only.
const dismissed = new Map<string, string>();

/**
 * A sticky toast's ×: hides it while its problem stays the same (`key`), for this page load. A different problem, or
 * the same one again after it cleared (`key` null), shows it again; so does a reload. A problem is never hidden for good.
 */
export function useStickyDismiss(kind: string, key: string | null): { hidden: boolean; dismiss: () => void } {
  const [, rerender] = useReducer((n: number) => n + 1, 0);
  useEffect(() => {
    if (key === null) dismissed.delete(kind);
  }, [kind, key]);
  return {
    hidden: key !== null && dismissed.get(kind) === key,
    dismiss: () => {
      if (key === null) return;
      dismissed.set(kind, key);
      rerender();
    },
  };
}

export function DismissButton({ onClick }: { onClick: () => void }) {
  return (
    <button
      type="button"
      aria-label="Dismiss"
      onClick={onClick}
      className="shrink-0 rounded p-1 text-neutral hover:text-ink"
    >
      <X className="size-4" aria-hidden />
    </button>
  );
}
