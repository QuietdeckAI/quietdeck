import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { notify } from "@/lib/notes";

/** Loads made-up mail into the empty Inbox, or clears it: either way the Inbox reloads. */
function useSamples(method: "POST" | "DELETE") {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => api("/api/inbox/samples", { method }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["inbox"] }),
    onError: (e) => void notify(e.message, { error: true, ms: 8000 }),
  });
}

/** On the empty Inbox before its first report: a look at the Inbox with made-up mail, before any setup. */
export function TrySamples() {
  const load = useSamples("POST");
  return (
    <Button variant="primary" className="mt-8" loading={load.isPending} onClick={() => load.mutate()}>
      Try it with sample mail
    </Button>
  );
}

/** The sample report's bar, in place of the chat box (there's no agent to talk to): Clear samples, then Approve All.
 * Its defaults show only the tick, without Change or View email (Report.tsx), for the same reason. */
export function SampleBar({ children }: { children: ReactNode }) {
  const clear = useSamples("DELETE");
  return (
    <div className="sticky bottom-0 z-10 mt-10 border-t border-rule bg-paper/95 pb-[env(safe-area-inset-bottom)] backdrop-blur-sm">
      <div className="relative mx-auto flex max-w-3xl items-center gap-2 px-4 py-3">
        <Button size="sm" variant="quiet" className="h-10" loading={clear.isPending} onClick={() => clear.mutate()}>
          Clear samples
        </Button>
        <span className="flex-1" aria-hidden />
        {children}
      </div>
    </div>
  );
}

/** The solo guide's step that connects the mail: gog's sign-in and `quietdeck-solo init`, in a terminal. */
const SET_UP_MAIL = "https://quietdeck.ai/docs/solo/#sign-gog-in-to-your-mail";

/** Under "All done." once every sample is approved: what comes next, and where to start it. */
export function SamplesDone() {
  return (
    <div className="mt-8 flex flex-col items-center gap-4 text-center">
      <p className="text-muted">That's how your mornings will look. Sign in to your mail to get your own report.</p>
      <Button variant="primary" asChild>
        <a href={SET_UP_MAIL} target="_blank" rel="noreferrer">
          Set up your mail
        </a>
      </Button>
    </div>
  );
}
