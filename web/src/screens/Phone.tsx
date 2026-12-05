import { useMutation } from "@tanstack/react-query";
import { Smartphone } from "lucide-react";
import { useEffect, useRef } from "react";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import type { PhoneCode } from "@/types/PhoneCode";

/** Where the phone app waits for its code: its own URL scheme. */
const APP_RETURN = "ai.quietdeck.app:/signin";

/**
 * The phone app's sign-in (sc-9230). The app opens `/phone?state=…&code_challenge=…` in its sign-in sheet
 * (ASWebAuthenticationSession, Custom Tabs), where the owner signs in as usual; the page then makes a one-time code
 * and hands it, with the app's own `state`, back to the app, which swaps it for a token of its own.
 *
 * With a PKCE challenge (S256) the page goes straight back: the code is made for that challenge, and the swap needs
 * the verifier only the app that opened the page holds, so a code sent to anyone else (a page someone else got the
 * owner to open; another Android app claiming the scheme) is useless. Without one (an older app) a tap is still what
 * lets a phone in.
 */
export function PhoneScreen() {
  const params = new URLSearchParams(window.location.search);
  const state = params.get("state") ?? "";
  const challenge = params.get("code_challenge");
  const valid = /^[A-Za-z0-9_-]{16,128}$/.test(state);
  const bound = challenge !== null && /^[A-Za-z0-9_-]{43}$/.test(challenge);
  const signIn = useMutation({
    mutationFn: () =>
      api<PhoneCode>(`/api/auth/phone/code${bound ? `?code_challenge=${encodeURIComponent(challenge)}` : ""}`, {
        method: "POST",
      }),
    onSuccess: (c) => {
      window.location.href = `${APP_RETURN}?code=${encodeURIComponent(c.code)}&state=${encodeURIComponent(state)}`;
    },
  });
  // Once per page: bound to the app's challenge, there's nothing to ask.
  const started = useRef(false);
  useEffect(() => {
    if (valid && bound && !started.current) {
      started.current = true;
      signIn.mutate();
    }
  }, [valid, bound, signIn]);
  return (
    <main className="mx-auto flex min-h-dvh max-w-sm flex-col justify-center px-4 py-16">
      <h1 className="mb-1 text-2xl">Quietdeck</h1>
      {valid && bound ? (
        signIn.error ? (
          <div className="mt-2 flex flex-col gap-4">
            <p className="text-danger">{signIn.error.message}</p>
            <Button variant="primary" onClick={() => signIn.mutate()}>
              Try again
            </Button>
          </div>
        ) : (
          <p className="text-muted">Signing the app in…</p>
        )
      ) : valid ? (
        <>
          <p className="text-muted">
            Sign the Quietdeck app on this phone in to your deck. It can do everything you can here.
          </p>
          <div className="mt-6 flex flex-col gap-4">
            <Button variant="primary" disabled={signIn.isPending || signIn.isSuccess} onClick={() => signIn.mutate()}>
              <Smartphone aria-hidden />
              Sign in the app
            </Button>
            {signIn.error && <p className="text-danger">{signIn.error.message}</p>}
          </div>
        </>
      ) : (
        <p className="text-muted">
          Open this page from the Quietdeck app’s sign-in: it’s how the app signs in to your deck.
        </p>
      )}
    </main>
  );
}
