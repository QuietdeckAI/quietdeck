import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";
import type { SessionRef } from "@/types/SessionRef";
import type { SessionRow } from "@/types/SessionRow";

/** The sessions running now. The deck's event stream keeps them current. */
export function useRunningSessions() {
  return useQuery({ queryKey: ["sessions", "running"], queryFn: () => api<SessionRow[]>("/api/sessions") });
}

/** The session that writes the report, if it's running. */
export function useReportAgent(by: SessionRef): SessionRow | undefined {
  const sessions = useRunningSessions().data ?? [];
  const inTab = sessions.filter((s) => s.node === by.node && s.tab === by.tab);
  // The same session if it's still there; else whatever runs in that tab now. A headless agent (solo) is listed as
  // `headless:<tab>` while each turn posts with its own Claude session ID, so an exact match never finds it, and the
  // Inbox called a running agent offline (Nathan, 28 Nov 2026).
  return inTab.find((s) => by.session_id === null || s.session_id === by.session_id) ?? inTab[0];
}

type AgentState = "working" | "idle" | "blocked" | "stopped" | "unreachable";

export function agentState(agent: SessionRow | undefined): AgentState {
  if (!agent?.running) return "stopped";
  if (!agent.node_online) return "unreachable";
  if (agent.status === "working") return "working";
  if (agent.status === "blocked") return "blocked";
  return "idle";
}

/**
 * Why a message can't reach the agent now, for the chat box's placeholder, or null while it can (and while the
 * sessions are still loading, so the box doesn't flash disabled). The deck refuses a message to a session that isn't
 * running rather than keep it (sc-11181).
 */
export function useAgentAway(by: SessionRef): string | null {
  const loaded = useRunningSessions().isSuccess;
  const state = agentState(useReportAgent(by));
  if (!loaded) return null;
  if (state === "stopped") return `${by.tab} isn't running, so it can't read messages`;
  if (state === "unreachable") return `Can't reach ${by.node}, so ${by.tab} can't read messages`;
  return null;
}

/** Bottom left of the chat bar: the agent's dot and what it's doing. Green idle, yellow working. */
export function AgentStatus({ by }: { by: SessionRef }) {
  const state = agentState(useReportAgent(by));
  // Not "offline": a headless agent runs only for each batch of mail, and isn't offline in between (Nathan, 28 Nov
  // 2026). It's idle then; "Not running" is a session that has ended, and the machine itself can be out of reach.
  const words = {
    working: "Working",
    idle: "Idle",
    blocked: "Waiting on you",
    stopped: "Not running",
    unreachable: `Can't reach ${by.node}`,
  }[state];
  return (
    <span
      role="status"
      title={`${by.tab} on ${by.node}: ${words.toLowerCase()}`}
      className="inline-flex h-10 min-w-0 shrink items-center gap-1.5 rounded-md border border-rule px-2.5 text-xs text-muted sm:shrink-0"
    >
      <span
        aria-hidden
        className={cn(
          "size-2 shrink-0 rounded-full",
          state === "idle" && "bg-ok",
          state === "working" && "bg-busy motion-safe:animate-pulse",
          state === "blocked" && "bg-busy",
          (state === "stopped" || state === "unreachable") && "bg-neutral",
        )}
      />
      <span className="truncate">{words}</span>
    </span>
  );
}
