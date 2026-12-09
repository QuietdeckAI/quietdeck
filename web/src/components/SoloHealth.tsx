import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { DismissButton, Toast, toastClass, useStickyDismiss } from "@/components/Toasts";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { type SetupProblem, setupProblem } from "@/lib/setupProblems";
import { cn } from "@/lib/utils";
import type { DeckInfo } from "@/types/DeckInfo";

/** `/api/solo/health`: what's wrong with the runner or its agent, in words. */
type SoloHealth = { ok: boolean; problems: string[] };

const POLL_MS = 60_000;

/**
 * Quietdeck solo only: what's wrong with the runner and its agent right now, polled every minute. Empty when all is
 * well, and on any other deck (which has no such endpoint, so the browser never asks it).
 */
export function useSoloProblems(): string[] {
  const info = useQuery({ queryKey: ["info"], queryFn: () => api<DeckInfo>("/api/info") });
  const solo = info.data?.solo === true;
  const health = useQuery({
    queryKey: ["solo-health"],
    enabled: solo,
    refetchInterval: POLL_MS,
    // 503 is the endpoint's answer when something is stale, with the problems in its body: not an error here.
    queryFn: async (): Promise<SoloHealth> => {
      const res = await fetch("/api/solo/health", { credentials: "same-origin" });
      if (res.status !== 200 && res.status !== 503) {
        return { ok: false, problems: [`Can't check the runner (HTTP ${res.status})`] };
      }
      return (await res.json()) as SoloHealth;
    },
  });
  if (!solo) return [];
  if (health.isError) return ["Can't check the runner: the deck didn't answer"];
  return health.data?.problems ?? [];
}

/** The setup problem toast's ×, until the problems change. */
export function useSoloDismiss(problems: string[]) {
  return useStickyDismiss("solo", problems.length > 0 ? problems.join("\n") : null);
}

/**
 * A toast that stays while the runner or its agent is failing, and goes once they recover: the first problem in one
 * line with its fix, and Details for the raw text (and any more problems).
 */
export function SoloHealthToast({ problems, onDismiss }: { problems: string[]; onDismiss: () => void }) {
  const [open, setOpen] = useState(false);
  const [first, ...more] = problems.map(setupProblem);
  return (
    <div
      role="alert"
      // On a wide screen as wide as its words, up to the stack's width: a short notice covers as little of the report as
      // it can. On a phone it spans the column, as the others do.
      className={cn(toastClass, "py-2 sm:ml-auto sm:w-fit sm:max-w-full")}
    >
      <div className="flex items-center gap-2">
        <p className="min-w-0 flex-1 text-ink">
          {first.text} <Fix problem={first} />
        </p>
        <Button size="sm" variant="quiet" className="shrink-0" aria-expanded={open} onClick={() => setOpen(!open)}>
          Details
        </Button>
        <DismissButton onClick={onDismiss} />
      </div>
      {open && (
        <div className="mt-2 max-h-64 overflow-y-auto border-t border-rule pt-2 pr-1">
          <Raw text={first.raw} />
          {more.length > 0 && <p className="mt-3 text-xs text-neutral">And {more.length} more:</p>}
          {more.map((p) => (
            <div key={p.raw} className="mt-2">
              <p className="text-ink">{p.text}</p>
              <Raw text={p.raw} />
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/** "Run `the command`." or a link to the docs that say how. */
function Fix({ problem }: { problem: SetupProblem }) {
  if (problem.command)
    return (
      <>
        Run <code className="rounded-sm bg-paper px-1 font-mono text-[0.9em] break-all">{problem.command}</code>
        {problem.after ?? "."}
      </>
    );
  if (problem.link)
    return (
      <a
        href={problem.link.href}
        target="_blank"
        rel="noreferrer"
        className="whitespace-nowrap text-accent underline underline-offset-2"
      >
        {problem.link.label}
      </a>
    );
  return null;
}

/** What the deck said, word for word: often a tool's own multi-line error. */
function Raw({ text }: { text: string }) {
  return <pre className="mt-1 font-mono text-xs whitespace-pre-wrap text-muted [overflow-wrap:anywhere]">{text}</pre>;
}

/** The same toast where there's no report yet (a new solo deck, the moment it matters most), in the same place. */
export function SoloHealthStack() {
  const problems = useSoloProblems();
  const { hidden, dismiss } = useSoloDismiss(problems);
  if (problems.length === 0 || hidden) return null;
  return (
    <Toast>
      <SoloHealthToast problems={problems} onDismiss={dismiss} />
    </Toast>
  );
}
