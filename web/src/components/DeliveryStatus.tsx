import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Loader2 } from "lucide-react";
import { agentState, useReportAgent } from "@/components/AgentStatus";
import { api } from "@/lib/api";
import { notify } from "@/lib/notes";
import type { Delivered } from "@/types/Delivered";
import type { ReportAnswer } from "@/types/ReportAnswer";
import type { SessionRef } from "@/types/SessionRef";

/**
 * Whether the agent is on this answer now: it's working, and started after the answer reached it. Work it began
 * earlier is something else; it reads the answer after that turn, which starts working again.
 */
function useWorkingOn(answer: ReportAnswer, by: SessionRef): boolean {
  const agent = useReportAgent(by);
  if (!answer.picked_up || agentState(agent) !== "working" || !agent) return false;
  return Date.parse(agent.status_changed_at) >= Date.parse(answer.answered_at) - 5000;
}

/** Right after "… is working on it": the agent is on it now. */
function InlineSpinner() {
  return <Loader2 aria-hidden className="ml-1.5 inline-block size-3 animate-spin align-[-1px]" />;
}

/**
 * What the line under a message of his says while the agent doesn't have it (sc-11569). The deck tries again every
 * minute until the agent is told, and for a day at most. The phone says the same (`Delivery.kt`).
 */
function notDeliveredLine(answer: ReportAnswer, tab: string): string {
  switch (answer.delivery) {
    case "told":
      return `Delivered to ${tab}, not read yet.`;
    case "gave_up":
      return "Not delivered. Stopped trying after a day.";
    default:
      return "Not delivered yet, trying again…";
  }
}

/** A message that hasn't reached its agent, and Send again, which tries now (sc-11156). */
function NotDelivered({ answer, by }: { answer: ReportAnswer; by: SessionRef }) {
  const qc = useQueryClient();
  const again = useMutation({
    mutationFn: () => api<Delivered>(`/api/report/answers/${answer.id}/send-again`, { method: "POST" }),
    onSuccess: () => {
      notify(`Sent to ${by.tab} again.`);
      void qc.invalidateQueries({ queryKey: ["inbox"] });
    },
    onError: (e) => void notify(`Not sent: ${e.message}`, { error: true, ms: 60_000 }),
  });
  return (
    <>
      {notDeliveredLine(answer, by.tab)}{" "}
      <button
        type="button"
        disabled={again.isPending}
        onClick={() => again.mutate()}
        className="whitespace-nowrap text-accent underline underline-offset-2 disabled:opacity-45"
      >
        {again.isPending ? "Sending…" : "Send again"}
      </button>
    </>
  );
}

/** Under a change or an answer: whether it reached the agent, and whether the agent is on it. */
export function SentStatus({ answer, by }: { answer: ReportAnswer; by: SessionRef }) {
  const working = useWorkingOn(answer, by);
  return (
    <span className="mt-1.5 block text-sm text-neutral">
      {!answer.picked_up ? (
        <NotDelivered answer={answer} by={by} />
      ) : working ? (
        <>
          {by.tab} is working on it
          <InlineSpinner />
        </>
      ) : (
        `${by.tab} has read it.`
      )}
    </span>
  );
}

/** Under his newest message while the agent hasn't replied: whether it reached the agent, and whether it's on it. */
export function ChatStatus({ answer, by }: { answer: ReportAnswer; by: SessionRef }) {
  const working = useWorkingOn(answer, by);
  return (
    <span className="mt-1 block pr-1 text-right text-xs text-neutral">
      {!answer.picked_up ? (
        <NotDelivered answer={answer} by={by} />
      ) : working ? (
        <>
          {by.tab} is working on it…
          <InlineSpinner />
        </>
      ) : (
        `${by.tab} has read it.`
      )}
    </span>
  );
}
