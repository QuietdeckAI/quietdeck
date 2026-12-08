import { useMutation, useQueryClient } from "@tanstack/react-query";
import { SendHorizontal, Square, Undo2 } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
import { AgentStatus, agentState, useAgentAway, useReportAgent } from "@/components/AgentStatus";
import { useUndoWindow } from "@/components/Report";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/input";
import { api } from "@/lib/api";
import { dismissNote, notify, replaceNote } from "@/lib/notes";
import { enterSends } from "@/lib/utils";
import { sessionKey } from "@/screens/Sessions";
import type { Delivered } from "@/types/Delivered";
import type { SessionRef } from "@/types/SessionRef";

/** The chat box under the report: plain words straight to the agent that writes it. Nothing is kept. Approve All
 * sits at its right end (children), the agent's status at its left, and one Stop for the agent and the run. */
export function ReportChatBox({
  doc,
  by,
  running,
  children,
  corner,
}: {
  /** Another document's slug: its chat goes to its own agent. */
  doc?: string;
  by: SessionRef;
  running: boolean;
  children?: ReactNode;
  /** In the bar's bottom-right corner, outside the column, on screens wide enough to have room ("Updated 2 min ago"). */
  corner?: ReactNode;
}) {
  const agent = by.tab;
  const session = useReportAgent(by);
  const working = agentState(session) === "working";
  // A session that has ended can't be messaged: the box says so instead of offering to.
  const away = useAgentAway(by);
  const qc = useQueryClient();
  // The one Stop: Esc in the agent's session while it works, and the end of a run of approved actions while one runs.
  const stop = useMutation({
    mutationFn: async () => {
      if (running) await api("/api/decisions/stop", { method: "POST" });
      if (working && session)
        await api("/api/sessions/interrupt", {
          method: "POST",
          body: { session: sessionKey(session.node, session.session_id) },
        });
    },
    onSuccess: () => void qc.invalidateQueries({ queryKey: ["inbox"] }),
    onError: (e) => void notify(`Couldn't stop: ${e.message}`, { error: true, ms: 60_000 }),
  });
  const [textValue, setText] = useState("");
  // "Sending to …" as a toast while the undo window runs and the message goes; it goes once delivered, or turns into
  // the error.
  const sendingNote = useRef<number | null>(null);
  const send = useMutation({
    mutationFn: (t: string) =>
      api<Delivered>(`/api/report/chat${doc ? `?doc=${encodeURIComponent(doc)}` : ""}`, {
        method: "POST",
        body: { text: t },
      }),
    // Delivered: the "Sending" toast just goes (no "Sent" toast).
    onSuccess: () => {
      if (sendingNote.current !== null) dismissNote(sendingNote.current);
      sendingNote.current = null;
    },
    onError: (e) => {
      const text = `Not sent to ${agent}: ${e.message}`;
      if (sendingNote.current !== null) replaceNote(sendingNote.current, text, { error: true, ms: 60_000 });
      else notify(text, { error: true, ms: 60_000 });
      sendingNote.current = null;
    },
  });
  // Sent after the undo window; Send is Undo meanwhile, which puts the text back.
  const undoWindow = useUndoWindow();
  const waiting = useRef("");
  const submit = () => {
    const t = textValue.trim();
    if (!t) return;
    waiting.current = t;
    setText("");
    if (sendingNote.current !== null) dismissNote(sendingNote.current);
    sendingNote.current = notify(`Sending to ${agent}…`, { ms: null });
    undoWindow.start(() => send.mutate(t));
  };
  const undo = () => {
    undoWindow.cancel();
    setText(waiting.current);
    if (sendingNote.current !== null) dismissNote(sendingNote.current);
    sendingNote.current = null;
  };
  return (
    <div className="sticky bottom-0 z-10 mt-10 border-t border-rule bg-paper/95 pb-[env(safe-area-inset-bottom)] backdrop-blur-sm">
      {corner && <div className="absolute right-4 bottom-3 hidden text-right xl:block">{corner}</div>}
      {/* On a phone the message box takes its own row above the buttons, which would otherwise squeeze it. */}
      <div className="relative mx-auto flex max-w-3xl flex-wrap items-center gap-2 px-4 py-3 sm:flex-nowrap">
        <AgentStatus by={by} />
        <Textarea
          rows={1}
          value={textValue}
          maxLength={8000}
          disabled={away !== null}
          placeholder={away ?? `Message ${agent}`}
          aria-label={`Message ${agent}`}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={enterSends(submit)}
          // Padding that centres one line in the 40px box, level with the buttons beside it (its line height
          // isn't a whole number of pixels); more lines grow the box from there.
          className="order-first min-h-10 basis-full py-[calc((2.5rem-2px-1lh)/2)] text-sm sm:order-none sm:basis-auto"
        />
        {/* Pushes the buttons to the right on a phone's second row. */}
        <span className="flex-1 sm:hidden" aria-hidden />
        {undoWindow.pending ? (
          <Button size="sm" variant="secondary" onClick={undo} aria-label="Undo the message" className="h-10 min-w-20">
            <Undo2 aria-hidden /> Undo
          </Button>
        ) : (
          // An icon on a phone, where the row also holds the agent's status in words.
          <Button
            size="sm"
            loading={send.isPending}
            disabled={!textValue.trim() || away !== null}
            onClick={submit}
            aria-label="Send"
            className="h-10 max-sm:w-10 max-sm:px-0 sm:min-w-20"
          >
            {!send.isPending && <SendHorizontal aria-hidden className="sm:hidden" />}
            <span className="max-sm:hidden">Send</span>
          </Button>
        )}
        {/* Nothing to stop while the agent isn't running and no approved actions run. */}
        {(away === null || running) && (
          <Button
            size="sm"
            variant="secondary"
            aria-label={running ? "Stop the approved actions" : `Stop ${agent}`}
            title={running ? "Stop carrying out the approved actions" : `Stop ${agent}: Esc in its session`}
            loading={stop.isPending}
            disabled={!working && !running}
            onClick={() => stop.mutate()}
            className="h-10"
          >
            {!stop.isPending && <Square aria-hidden className="size-3 fill-current" />}
            <span className="max-sm:sr-only">Stop</span>
          </Button>
        )}
        {children}
      </div>
    </div>
  );
}
