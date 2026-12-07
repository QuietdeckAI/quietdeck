import { useQuery } from "@tanstack/react-query";
import { setTabBadge } from "@fleetlayer/tab-badge";
import { useEffect } from "react";
import { api } from "@/lib/api";
import type { AuthState } from "@/types/AuthState";
import type { MailBadges } from "@/types/MailBadges";
import type { Settings } from "@/types/Settings";

const BASE_ICON = "/icon.svg";
const BASE_TITLE = "Quietdeck";
const FONT = '"Geist Variable", ui-sans-serif, sans-serif';

/** How many emails wait for the person in the Inbox (the Inbox tab's own count: open cards' threads, so nothing once
 * it says "All done."), on the tab's icon, the installed app's icon and in its title, while "Show the pending count on
 * the tab icon" is on (Settings). Nothing at zero. The live updates keep it current. */
export function TabBadge() {
  const auth = useQuery({ queryKey: ["auth"], queryFn: () => api<AuthState>("/api/auth/state") });
  const signedIn = auth.data?.signed_in === true;
  const settings = useQuery({
    queryKey: ["settings"],
    queryFn: () => api<Settings>("/api/settings"),
    enabled: signedIn,
  });
  const on = signedIn && settings.data?.show_pending_count === true;
  const badges = useQuery({
    queryKey: ["mail-badges"],
    queryFn: () => api<MailBadges>("/api/mail/badges"),
    enabled: on,
  });
  const count = on ? (badges.data?.inbox ?? 0) : 0;

  // The badge is drawn by @fleetlayer/tab-badge (Fleetlayer's crates/fleetlayer-tab-badge, first written here).
  useEffect(() => {
    void setTabBadge(count, { icon: BASE_ICON, title: BASE_TITLE, font: FONT, appBadge: true });
  }, [count]);
  return null;
}
