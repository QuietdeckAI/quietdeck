# Send alerts to the agent that owns them

Once your services are monitored, alerts start arriving: a pod crash-looping, a disk filling up, a sync that failed.
Each one is for a particular agent, the one that runs that service and can fix it. Sent to your inbox, or to the triage
agent as a card each, they bury the mail you need to read, and someone still has to pass each one on.

On [Fleetlayer](with-fleetlayer.md), each sender gets a webhook endpoint of its own, and every alert from it goes
straight to the session that owns the service. Alerts never reach your Inbox; the triage agent only hears how many
there were, for a line in its report.

Quietdeck used to receive webhooks itself (`quietdeck hooks`, Settings → Webhooks, a second port on the deck). That's
gone: Fleetlayer's endpoints do the same with more senders, signatures and parsers, and the old command and API routes
answer that they moved.

## How it works

1. You make an endpoint for one sender in Fleetlayer, which puts its deliveries on a channel:
   `fleetlayer-control endpoint add --label talira-alerts --channel talira-alerts` prints its URL once.
2. The owning session subscribes to the channel: `fleetlayer subscribe talira-alerts`, with `--start` so an alert
   starts it when it isn't running.
3. You put the endpoint's URL in the sender's config: Alertmanager, Gatus, Argo CD, GitHub, Sentry, CircleCI or
   anything that posts JSON.
4. Each alert reaches the owning session as an event, marked as outside data.
5. The deck counts the channel's events into the triage agent's next wake-up as handled, and never wakes it for them.

Fleetlayer's [Events](https://fleetlayer.ai/docs/events/#webhooks-a-senders-deliveries-as-events) page covers the
endpoints, their readers, filters and signatures, and its
[monitoring guide](https://fleetlayer.ai/docs/guides/monitoring/#6-route-each-alert-to-the-session-that-owns-the-service)
shows how to point each sender at one.

## What the triage agent sees

List the endpoints' channels in the deck's environment, each with the session that owns it if you like:

```sh
QUIETDECK_FLEETLAYER_HANDLED_CHANNELS="talira-alerts=talira infra@agents-talira,ci-failures"
```

The deck reads them from Fleetlayer's event log with its read token, alongside the Matrix rooms
(`QUIETDECK_FLEETLAYER_ROOM_CHANNELS`), and keeps none of their events. Each one counts into the triage agent's next
wake-up, which isn't sent for these alone:

```text
Handled by their owners since your last wake-up, for a line in the report's archive (scale and gist, never a card
each): 42 in talira-alerts (→ talira infra@agents-talira).
```

A channel listed without an owner reads "(→ its owner)". The agent writes one line in the report's archive, such as
"42 cluster alerts went to talira infra", and doesn't open each one.

## When the owner is offline

Fleetlayer keeps every event for 30 days. A subscription with `--start` starts the owning session for an event it
can't deliver; without it, the session reads what it missed with `fleetlayer events`. A channel nobody subscribes to
goes to its fallback session, which can be the triage agent.

## Where this lives in Quietdeck

- Counting the handled channels:
  [crates/quietdeck-server/src/fleetlayer_events.rs](https://github.com/QuietdeckAI/quietdeck/blob/main/crates/quietdeck-server/src/fleetlayer_events.rs)
- The wake-up's handled line:
  [crates/quietdeck-node/src/runner/mail.rs](https://github.com/QuietdeckAI/quietdeck/blob/main/crates/quietdeck-node/src/runner/mail.rs)
