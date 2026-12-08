import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Section } from "@/components/SettingsSection";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { when } from "@/lib/format";
import { appleMobile, currentSubscription, installed, pushPossible, subscribe } from "@/lib/push";
import type { PushConfig } from "@/types/PushConfig";
import type { PushDevice } from "@/types/PushDevice";

/** Pings reach the phone by web push. Nothing else is pushed. */
export function Notifications() {
  const qc = useQueryClient();
  const config = useQuery({ queryKey: ["push", "config"], queryFn: () => api<PushConfig>("/api/push") });
  const devices = useQuery({ queryKey: ["push", "devices"], queryFn: () => api<PushDevice[]>("/api/push/devices") });
  const mine = useQuery({
    queryKey: ["push", "this-device"],
    queryFn: async () => (await currentSubscription())?.endpoint ?? null,
  });
  const refresh = () => void qc.invalidateQueries({ queryKey: ["push"] });
  const turnOn = useMutation({
    mutationFn: async (publicKey: string) =>
      api<PushDevice[]>("/api/push/devices", { method: "POST", body: await subscribe(publicKey) }),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: async (endpoint: string) => {
      if (endpoint === mine.data) await (await currentSubscription())?.unsubscribe();
      return api<PushDevice[]>("/api/push/devices/remove", { method: "POST", body: { endpoint } });
    },
    onSuccess: refresh,
  });
  const key = config.data?.public_key;
  const thisOne = devices.data?.some((d) => d.endpoint === mine.data) ?? false;
  const error = config.error ?? devices.error ?? turnOn.error ?? remove.error;
  return (
    <Section title="Notifications">
      <p className="mb-3 max-w-[65ch] text-sm text-neutral">
        Pings only: an agent pings when something can’t wait a few hours, such as a reply on a thread you watch.
      </p>
      {config.isSuccess && !key && (
        <p className="text-muted">
          Web push is off on this deck: it needs VAPID keys.{" "}
          <a
            href="https://quietdeck.ai/docs/run-your-own-deck/#pings-on-your-phone"
            target="_blank"
            rel="noreferrer noopener"
            className="underline underline-offset-4"
          >
            Pings on your phone
          </a>{" "}
          says how to make them.
        </p>
      )}
      {key && !pushPossible() && (
        <p className="text-muted">
          {appleMobile() && !installed()
            ? "On an iPhone or iPad, add Quietdeck to your Home Screen (Share, then Add to Home Screen) and open it from there to turn notifications on."
            : "This browser can’t take push notifications."}
        </p>
      )}
      {key && pushPossible() && mine.isSuccess && !thisOne && (
        <Button loading={turnOn.isPending} onClick={() => turnOn.mutate(key)}>
          Turn on notifications on this device
        </Button>
      )}
      {(devices.data?.length ?? 0) > 0 && (
        <ul className="mt-3 flex flex-col divide-y divide-rule rounded-lg border border-rule bg-paper-2">
          {devices.data?.map((d) => (
            <li key={d.endpoint} className="flex items-center justify-between gap-4 p-4">
              <span className="min-w-0">
                <span className="block">
                  {d.device ?? "A device"}
                  {d.endpoint === mine.data && <span className="text-neutral"> (this device)</span>}
                </span>
                <span className="block text-sm text-neutral">
                  {d.last_ok_at ? `Last reached ${when(d.last_ok_at)}` : `Added ${when(d.created_at)}, not reached yet`}
                </span>
              </span>
              <Button
                variant="quiet"
                size="sm"
                loading={remove.isPending && remove.variables === d.endpoint}
                onClick={() => remove.mutate(d.endpoint)}
              >
                Turn off
              </Button>
            </li>
          ))}
        </ul>
      )}
      {error && (
        <p role="alert" className="mt-2 text-sm text-danger">
          {error.message}
        </p>
      )}
    </Section>
  );
}
