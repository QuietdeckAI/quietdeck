import { useMutation } from "@tanstack/react-query";
import { Smartphone } from "lucide-react";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import type { PhoneCode } from "@/types/PhoneCode";

/** Where the phone app waits for its code: its own URL scheme, which only the app opens. */
const APP_RETURN = "ai.quietdeck.app:/signin";

/**
 * The phone app's sign-in (sc-9230). The app opens `/phone?state=…` in its sign-in sheet (ASWebAuthenticationSession,
 * Custom Tabs), where the owner signs in as usual; a tap here makes a one-time code and hands it, with the app's own
 * `state`, back to the app, which swaps it for a token of its own. The tap is what lets a phone in: nothing happens on
 * opening the page.
 */
export function PhoneScreen() {
  const state = new URLSearchParams(window.location.search).get("state") ?? "";
  const valid = /^[A-Za-z0-9_-]{16,128}$/.test(state);
  const signIn = useMutation({
    mutationFn: () => api<PhoneCode>("/api/auth/phone/code", { method: "POST" }),
    onSuccess: (c) => {
      window.location.href = `${APP_RETURN}?code=${encodeURIComponent(c.code)}&state=${encodeURIComponent(state)}`;
    },
  });
  return (
    <main className="mx-auto flex min-h-dvh max-w-sm flex-col justify-center px-4 py-16">
      <h1 className="mb-1 text-2xl">Quietdeck</h1>
      {valid ? (
        <>
          <p className="text-muted">Sign the Quietdeck app on this phone in to your deck. It can do everything you can here.</p>
          <div className="mt-6 flex flex-col gap-4">
            <Button variant="primary" disabled={signIn.isPending || signIn.isSuccess} onClick={() => signIn.mutate()}>
              <Smartphone aria-hidden />
              Sign in the app
            </Button>
            {signIn.error && <p className="text-danger">{signIn.error.message}</p>}
          </div>
        </>
      ) : (
        <p className="text-muted">Open this page from the Quietdeck app’s sign-in: it’s how the app signs in to your deck.</p>
      )}
    </main>
  );
}
