import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { Header } from "@/components/Header";
import { Toasts } from "@/components/Toasts";
import { api, setSignedOutHandler } from "@/lib/api";
import { useDeckEvents } from "@/lib/events";
import { navigate, usePath } from "@/lib/route";
import { ThreadsScreen } from "@/screens/Threads";
import { FocusScreen } from "@/screens/Focus";
import { HistoryScreen } from "@/screens/History";
import { StatusScreen } from "@/screens/Status";
import { InboxScreen } from "@/screens/Inbox";
import { MailScreen } from "@/screens/Mail";
import { useHomeEndInTextBoxes } from "@/lib/homeEnd";
import { LaterScreen } from "@/screens/Later";
import { RulesScreen } from "@/screens/Rules";
import { SessionScreen } from "@/screens/Session";
import { SessionPageScreen } from "@/screens/SessionPage";
import { SessionsScreen } from "@/screens/Sessions";
import { SettingsScreen } from "@/screens/Settings";
import { SignInScreen } from "@/screens/SignIn";
import { PhoneScreen } from "@/screens/Phone";
import { SnapshotScreen } from "@/screens/Snapshot";
import type { AuthState } from "@/types/AuthState";
import { tabAt, topTabs, useDocuments } from "@/lib/documents";
import type { Document } from "@/types/Document";

export function App() {
  const qc = useQueryClient();
  const auth = useQuery({
    queryKey: ["auth"],
    queryFn: () => api<AuthState>("/api/auth/state"),
  });
  const signedIn = auth.data?.signed_in === true;

  useEffect(() => setSignedOutHandler(() => void qc.invalidateQueries({ queryKey: ["auth"] })), [qc]);
  useDeckEvents(signedIn);
  useHomeEndInTextBoxes();

  if (auth.isPending) return null;
  if (auth.isError) {
    return (
      <main className="mx-auto max-w-md px-4 py-24 text-muted">
        <h1 className="mb-2 text-xl text-ink">The deck isn’t answering</h1>
        <p>{auth.error.message}</p>
      </main>
    );
  }
  if (!signedIn) return <SignInScreen setupNeeded={auth.data.setup_needed} signin={auth.data.signin ?? false} />;
  // The phone app's sign-in sheet: a page of its own, without the deck's header.
  if (window.location.pathname === "/phone") return <PhoneScreen />;
  return (
    // One column at least the screen's height: the header, then the screen, which can fill the rest (the Inbox does,
    // so its bar sits at the bottom with no scroll), without adding up pixel heights that rounding can upset.
    <div className="flex min-h-dvh flex-col">
      <Header />
      <Toasts />
      {/* The rest of the screen, as a column: the Inbox grows to fill it (flex-1). Every screen's root is full width
          here (w-full), so a centred `mx-auto max-w-*` root lays out as it would in a plain block. */}
      <div className="flex flex-1 flex-col [&>*]:w-full">
        <Screen />
      </div>
    </div>
  );
}

/**
 * Back from the passkey page, which returns to the deck's root with `?fleet_approve=<id>`: go on to the Work tab,
 * keeping the parameter, where FleetRequests approves the window.
 */
function useFleetApproveReturn(docs: Document[] | undefined, path: string) {
  useEffect(() => {
    if (!docs || !new URLSearchParams(window.location.search).has("fleet_approve")) return;
    const work = topTabs(docs).find((t) => t.docs.some((d) => d.kind === "work"));
    if (work && work.path !== path) navigate(work.path + window.location.search, { replace: true });
  }, [docs, path]);
}

function Screen() {
  const path = usePath();
  const docs = useDocuments().data;
  useFleetApproveReturn(docs, path);
  const tab = tabAt(docs, path);
  if (tab) return <InboxScreen key={tab.path} tab={tab} />;
  // `/cards` was the screen's old address.
  if (path === "/focus" || path.startsWith("/focus/")) return <FocusScreen />;
  if (path.startsWith("/threads") || path.startsWith("/cards")) return <ThreadsScreen />;
  if (path.startsWith("/history/inbox/")) {
    const id = Number(path.split("/")[3]);
    if (Number.isInteger(id)) return <SnapshotScreen key={id} id={id} />;
  }
  if (path.startsWith("/history")) return <HistoryScreen />;
  if (path.startsWith("/status")) return <StatusScreen />;
  if (path.startsWith("/drafts")) return <MailScreen key="draft" kind="draft" />;
  if (path.startsWith("/sent")) return <MailScreen key="sent" kind="sent" />;
  if (path.startsWith("/later")) return <LaterScreen />;
  if (path.startsWith("/rules")) return <RulesScreen />;
  if (path.startsWith("/settings")) return <SettingsScreen />;
  if (path.startsWith("/sessions")) {
    // /sessions, /sessions/<machine>/<session ID>, /sessions/<machine>/<session ID>/page
    const [, , node, sessionId, page] = path.split("/").map(decodeURIComponent);
    if (node && sessionId && page === "page")
      return <SessionPageScreen key={`${node}/${sessionId}`} node={node} sessionId={sessionId} />;
    if (node && sessionId) return <SessionScreen key={`${node}/${sessionId}`} node={node} sessionId={sessionId} />;
    return <SessionsScreen />;
  }
  return <InboxScreen />;
}
