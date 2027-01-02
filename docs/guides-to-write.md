# Guides to write

Nathan (25 November 2026): "we're implementing so much stuff and solving so many problems in quick sessions, and almost
all of it is needed by everyone to build a robust and secure cluster of AI agents." Each entry below is something we
solved or decided for ourselves that belongs in Quietdeck's published guides. **Add an entry in the same change that
solves the problem**, with where the knowledge lives now, so nothing is lost before the guides are written. Strike an
entry through only when its guide is in `docs/`.

Drafts other sessions wrote for these are in `docs/drafts/`.

Guides about running agents in general belong on Fleetlayer's site (fleetlayer.ai/guides/), agreed with the
`fleetlayer docs` session on 27 November 2026; a struck entry says where its guide is. Quietdeck's guides link there.

## Running agents

- ~~**Moving a session to another machine.**~~ Written: `docs/guides/move-a-session.md`. Handoffs, the access manifest, `handoff claim`, closing the old session.
  Now: `skills/move-session/SKILL.md`, and the quietdeck move (h_2, 24 November).
- **Agents addressed by role, not tab name.** Why a role setting beats a tab name hard-coded across runner configs,
  triage tabs, instructions and skills; lightweight agents any session can take on. Now: build plan "Agents are
  addressed by role, not tab name (25 November)". Not built yet.
- **Monitoring the sessions that must stay up.** Long-running agents with responsibilities (triage, infrastructure,
  a queue worker) are marked monitored, and the node pings a heartbeat URL while each runs, so Gatus, Healthchecks or
  Cronitor alerts when one stops; the rest can be closed any time. Agents propose it on a card and the person
  approves. Now: build plan (Nathan, 25 November). Not built yet.
- ~~**No trust prompts for agent sessions.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/unattended-agents/. Claude Code keeps folder trust in `~/.claude.json`
  (`projects.<path>.hasTrustDialogAccepted`). Despite what we first thought, a trusted parent doesn't cover the folders
  inside it: Claude Code 2.1.332 prompted in `~/code/obsidian-livesync` on a Mac whose `/` and `~/code` were both
  trusted (27 November), so mark the exact folder every time. It never remembers the home folder, so sessions
  shouldn't start there: the node marks a new session's own folder trusted and moves a home-folder start to
  `~/Notes/Agents/<tab>`. Now: `crates/quietdeck-node/src/control.rs` (25 and 27 November).
- ~~**Every agent-facing command needs a timeout.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/unattended-agents/. A CLI waiting on a socket or HTTP call with no limit hangs an
  agent's turn forever when the other end restarts mid-request (a node restart during `msg send`, 25 November): the
  agent can't recover by itself. Quietdeck's CLI: 10 seconds for the local node, 3 to connect and 30 in all for the
  deck, 5 end to end for a message (the deck's delivery 4, a herdr prompt 3). Now: `crates/quietdeck-cli/src/client.rs`.
- ~~**Agent tools must work without a login session.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/node-services/. `sudo -u <user>` and cron jobs have no `XDG_RUNTIME_DIR`, so a
  CLI that finds its daemon's socket through it fails for exactly the separate agent users (triage, talira). The CLI
  now falls back to `/run/user/<uid>/`. Now: `crates/quietdeck-cli/src/client.rs` (25 November).
- ~~**Sessions survive a reboot.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/node-services/. herdr resumes Claude Code sessions after a VM restart, with their conversation;
  background processes and the session's temporary scratchpad don't survive. Now: the agents VM restart, 25 November.
- **Per-machine instructions.** A shared global instructions file for every machine, plus one file per machine
  (`CLAUDE.this-machine.md`, which the sync leaves out) for what holds only there: no browser, no Touch ID, how to
  reach the other machines. Now: Nathan's global instructions and the homeserver repo's agents VM role.
- ~~**Agents propose, the person approves.**~~ Written: `docs/guides/propose-approve.md`. Subscriptions, monitoring, rules and new sessions are proposed by agents
  on cards and approved by the person, never written into a config file the person has to edit. Now: Nathan, 25
  November (build plan).
- **Two scratchpads per agent.** A wiped one (`/tmp`, the session scratchpad) and a kept, synced one in the notes
  vault, named after the role. Now: Nathan's global instructions, "Agents' scratchpads: one wiped, one kept".
- ~~**Builds off the laptop.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/agents-building-software/. Heavy Rust builds and tests on a build server (`scripts/on-dev`), heavy-build leases, why
  a laptop's disk fills. Now: `AGENTS.md`, and Fleetlayer's `docs/plugins/leases.md` (`fleetlayer-dev-slot`).

- **Continuous deployment without races.** CI builds the image and commits its digest to the infra repo with a
  deploy key; production only moves forward (an ancestry check before each push), main's runs queue, migrations may
  only add during a rolling deploy, Argo CD backs up before and checks after. Why not an image updater (build order
  isn't commit order). Now: `deploy/README.md` "Continuous deployment", Talira's `internal-docs/deploying.md`.

- ~~**Agents driving your own browser.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/browser/. One of the things people do most (Nathan, 25 November): any agent on any
  machine controls the person's real, signed-in Chrome, reusing its cookies, and asks them to sign in in a tab when
  needed. Playwright MCP's extension, its server on the Mac per session (tab groups keep sessions apart), reached over
  SSH or Tailscale SSH; later Quietdeck as the gate (allowlist, approvals, audit, kill switch), never as the pipe. Now:
  build plan "Your own browser, from any agent", `~/Notes/Agents/browser/chrome-control-research.md`.

- ~~**Agents messaging each other: never paste into a terminal.**~~ Written: `docs/guides/agents-messaging.md`. An agent whose `SendMessage` failed (the target was on
  another machine, with Remote Control off) found the tab with `herdr machine list` and pasted its report in with
  `herdr agent prompt`. It landed in the middle of a message Nathan was typing and mangled it. Fix: agents use
  `SendMessage` on the same machine and `quietdeck msg send` across machines or when `SendMessage` says a session
  isn't reachable, and never paste into another Claude session. The relay's own herdr fallback stays (Nathan, 26 Nov
  2026): it's only for sessions with no messaging socket. Now: Nathan's shared CLAUDE.md, "Messaging Nathan's herdr
  sessions" (26 November).

- ~~**Mirrored transcripts get summarised twice.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/day-to-day/. On a machine with one Unix user per agent, a root timer
  (`agents-mirror`, every 2 minutes) copies each agent user's Claude project into the main user's home, so its
  memory syncs and its transcripts reach the archive. Anything that sweeps the main user's `~/.claude/projects` then
  sees the other user's live transcript as its own, and summarised it under the wrong node, beside that user's own
  node. Fix: a summariser takes only sessions whose recorded cwd is inside its own user's home. Now: Fleetlayer
  6cc8de8 (plugin) and Quietdeck b306e6a (`summaries/transcript.rs`, `under_home`), 26 November.

## The triage agent

- ~~**Giving an agent with no mail tools the mail itself.**~~ Written: `docs/guides/headless-agent-one-cli.md`. Quietdeck solo's agent can only run quietdeck commands, so
  the runner reads each new message (gog's `--sanitize-content`: no HTML, no links) and puts it in the wake-up between
  `<email>` tags, each message cut at 3,000 characters, at most 25 per wake-up, headers flattened to one line with
  `<` and `>` replaced, and any `</email` in the text broken so it can't close its tag. The untrusted-input line goes
  above them. On the very first run, the inbox's 25 newest messages count as new, so the first round has something to
  triage. Now: `mail_block` in `crates/quietdeck-node/src/runner/mod.rs`, `recent` in `mail.rs` (27 November).
- **rust-embed serves nothing from a debug build on another machine.** The deck embeds the web app with rust-embed,
  which embeds only in release builds: a debug build reads `web/dist` from the build machine's disk at runtime, so a
  debug binary copied elsewhere shows "This build has no web app". Copy release builds. Found while setting up the
  solo toast QA (27 November).
- ~~**A local web app is not safe just because it's on localhost.**~~ Written: `docs/guides/localhost-web-app.md`. Quietdeck solo's deck has no passkeys, and any
  page the person visits can post to `http://127.0.0.1:<port>` (CSRF: form posts and no-cors fetches carry no auth
  but still act) or read it through DNS rebinding. So the deck checks every request's Host against its own loopback
  address and port, signs a browser in only through a one-time link (`quietdeck-solo open`: 5 minutes, used up on
  first visit) rather than trusting by address, needs its own Origin (or Referer) on anything that changes state, and
  answers no CORS preflight, which is what keeps a page from sending a Bearer token cross-origin. Each refusal has a
  test. Footgun: passkeys (webauthn-rs) refuse an IP address as the relying party, so the deck's public URL is
  `http://localhost:<port>` while links use 127.0.0.1. Now: `crates/quietdeck-server/src/solo.rs` (27 November).
- ~~**"Text file busy" in tests that write a script and run it.**~~ Written: `docs/guides/mail-through-gog.md`. A test that writes a fake CLI and executes it at
  once fails now and then under a parallel run: another thread's fork can hold the new file open for writing until
  its exec, and the kernel refuses to run a file open for writing (ETXTBSY). The runner retries a spawn briefly on
  that error, which also covers a CLI being upgraded in place. Now: `spawn` in
  `crates/quietdeck-node/src/runner/gog.rs` (27 November).
- ~~**A headless agent limited to one CLI.**~~ Written: `docs/guides/headless-agent-one-cli.md`. For Quietdeck solo, each message is one `claude -p` turn on the same
  conversation (`--resume=<id>`, the ID from `--output-format=json`'s result, kept in the state directory), the prompt
  on stdin. `--permission-mode=dontAsk` refuses whatever isn't allowed without a prompt nobody would answer,
  `--tools=Bash` with one `--allowedTools=Bash(quietdeck <subcommand>:*)` per triage subcommand leaves only those
  (not `msg send` or `session start`: the agent reads untrusted mail), and `--strict-mcp-config`
  drops the user's MCP servers, so the agent has no mail tools of its own. Footgun: `--allowedTools` takes a list,
  so write it `--allowedTools=<rule>`, or a bare value after it swallows the next argument. Checked for real on 27
  November with Claude Code 2.1.332: `quietdeck --version` ran, `ls /` was refused and listed in
  `permission_denials`, a resumed turn remembered the last, and with the narrowed rules `quietdeck cards` ran while
  `quietdeck msg` and `quietdeck session` were refused. Identity: a turn has no tab, so the node records each turn's
  pid while it runs (removed when the child exits, times out or is killed, so a reused pid inherits nothing) and gives
  the CLI calls it starts the agent's tab and the turn's session ID; a new conversation gets its ID up front
  (`--session-id`). Now: `crates/quietdeck-node/src/runner/headless.rs` and `local.rs` (`HeadlessTurns`).
- ~~**Mail through gog, without Executor.**~~ Written: `docs/guides/mail-through-gog.md`. For Quietdeck solo, `runner.mail: gog` runs the user's own gog CLI
  (signed in with `gog auth add <address> --services gmail`) for every mail tool. Footguns: gog's `gmail history`
  asks Gmail for new messages only and prints bare IDs (no labels, threads, archives or deletions), and gog has no
  getProfile. So the runner reads each new message's labels with `gog gmail raw <id> --format minimal`, starts from
  the newest message's historyId (never a backfill), and finds threads that left the inbox by comparing two complete
  `gog gmail search --ids-only --all in:inbox` listings: a failed or partial listing changes nothing. gog's exit
  codes are stable (5 not found, 4 sign-in needed), so errors are told apart by code, not by text. Every ID goes in
  only if it looks like a Gmail ID and every value as `--flag=value`, so mail content can't become a flag, and a
  draft's body goes on stdin. Now: `crates/quietdeck-node/src/runner/gog.rs` (27 November). Not yet run against a
  real mailbox.
- ~~**The triage agent on its own Unix user and node.**~~ Written: `docs/guides/triage-agent-own-user.md`. It reads untrusted mail with permissions skipped, so no
  credentials or repos may share its user; its own node and herdr; how other sessions reach it. Now:
  `docs/drafts/homeserver-guides.md`, the homeserver repo's agents VM role.
- ~~**While you read the Inbox, nothing new lands.**~~ Written: `docs/guides/while-you-read.md`. Presence, held wake-ups, "while I'm reading" rules (RE2), toasts,
  Approve All's ten-second settle window. Now: `docs/run-your-own-deck.md` (a paragraph), commit 3b8de63. Needs a full
  guide with the reasoning: a page that changes under the person is how a wrong approval happens.
- ~~**Archiving in Gmail yourself keeps the report in step.**~~ Written: `docs/guides/archive-in-gmail.md`. Mail archived or deleted on a phone or in the browser
  leaves the inbox, the runner confirms each thread has really gone (every message, not one), the deck resolves the
  cards whose threads have all left, and the agent tidies the report, or marks it done with `quietdeck report done` so the
  Inbox says "All done." The history tool needs `labelRemoved` and `messageDeleted`. Now: `deploy/node.example.yaml`,
  `crates/quietdeck-server/src/mail.rs` (`threads_left`), the email-triage skill (25 November).
- **A smaller context window for the triage agent.** Triage doesn't need a huge context to do its job well, so
  Nathan set the `quietdeck triage` session's autocompact window to 300k tokens (25 November): it compacts sooner and
  each turn costs less. Set it when setting up a triage agent for someone. Now: the triage session's own settings
  (Nathan set it by hand; record the exact setting here when the setup is scripted).
- ~~**What plain code may read.**~~ Written: `docs/guides/headless-agent-one-cli.md`. The runner reads headers, labels and snippets but never logs them; plain code is the
  safe place to read untrusted text (no prompt injection), so "never read content" isn't a rule worth keeping.
  Now: this conversation (25 November), `crates/quietdeck-node/src/runner/mail.rs`.

## Inputs beyond email

- ~~**Matrix as a message source.**~~ Written: `docs/guides/matrix-source.md`. A service user, an end-to-end encrypted room, the device and crypto store kept on
  one node, `quietdeck messages`, `quietdeck-node matrix-check`, cards with account `matrix`. Now: sc-7779,
  `deploy/node.example.yaml`, commits ec81b71 to 23de605.
- **Alerts forwarded to the agent that owns the service.** Subscriptions from a channel to a role, written by agents
  and approved by the person; retries and a fallback to triage. Now: the design sent to planning (25 November). Not
  built yet.

- ~~**Alerts go straight to the agent that owns them.**~~ Written: `docs/guides/alerts-to-owners.md`. A webhook per sender (Alertmanager, Argo CD notifications,
  Gatus), approved by the person, delivered to the owning session as outside data; the triage agent only folds a count
  into the report ("42 alerts about memory; talira infra handled them"), never a card per alert (Nathan, 25 November).
  An alert whose owner is offline falls back to triage. Now: `deploy/README.md` "Webhooks",
  `crates/quietdeck-server/src/hooks.rs`, build plan 3.7.

## Watching everything in the background

- **Every background thing has a check that alerts, and an agent listens.** Heartbeats for scheduled jobs, health
  checks for daemons, checks that catch "running but not working", alerts to a Matrix room, and the owning agent
  fixing it. Now: Nathan's global instructions, "Everything in the background is watched, and an agent fixes it".
- ~~**A dead man's switch for the alert path.**~~ Written: `docs/guides/propose-approve.md`. Alertmanager's Watchdog posts to its own Matrix room every 30 minutes;
  the node's Matrix reader turns each post into a ping to Healthchecks.io (plain code, no card, no agent, no tokens),
  so if Prometheus, Alertmanager, the bridge, Synapse or the reader dies, the silence emails the person. Now:
  `deploy/node.example.yaml` (`matrix.heartbeats`), Nathan's approval on 25 November.
- **Health endpoints for Quietdeck's own parts.** Each node, the runner and the Matrix reader, for Gatus; alerting
  that doesn't depend on Quietdeck when Quietdeck is the thing that's down. Now: the design sent to planning (25
  November). Not built yet.
- **A Machines view.** Which machines run, what each is, up or down and last restart, which agents run where, load and
  disk per session and build, announced restarts. Now: build plan "A Machines view on the deck"; System design
  "Machines and internal notifications (23 November)". Not built yet.

## Security and access

- **Zones of trust and a network map.** Which agents are trusted alike, the flows between zones, generating the map
  from the repos, Tailscale ACL tests. Now: Notes, "Security and access".
- **Access levels: none, read-only, read-write.** For file mounts, Quietdeck's messaging and sessions, and services;
  spaces, principals and roles. Now: Notes, "Security and access". Waiting on Nathan's decision; a draft is parked on
  branch `acl-v1` (local only).
- **Secrets the person pastes in.** Create the stub 1Password item first, then name it. Now: Nathan's global
  instructions. `docs/secrets-management.md` covers the rest.

- **Proposals under discussion** (nothing decided; don't build from them): one front door for outside text (P1), a
  coordination log of who asked whom (P3), gates on outward actions (P4). Now: the proposals page,
  https://rag.docspring.io/artifacts/nathan/2026-11-25-agent-security-architecture, and Notes, "Security and access".

## Setting up a machine

- **Signing in to the deck through Fleetlayer's sign-in service.** The deck is an OpenID Connect client of
  fleetlayer-signin (Fleetlayer's own `fleetlayer-oidc` crate, as a git dependency at a release tag), beside passkeys,
  with its own owner check because the sign-in service only says who someone is. Footguns: a `SameSite=Strict` session
  cookie set on the callback isn't sent on the redirect that follows (answer with a page that moves on); the
  `fleetlayer-oidc` crate's `testing` fake issuer needs rsa 0.10, which clashes with webauthn-rs's release candidate
  under `--locked`, so the deck's tests sign with `jsonwebtoken` and a test-only key. Now:
  `docs/guides/with-fleetlayer.md` ("Sign in through Fleetlayer"), `crates/quietdeck-server/src/signin.rs`.
- **Sessions the deck starts, through Fleetlayer.** The node asks its Fleetlayer node (`node/session_open`,
  `node/session_close`), so the agent's flags come from Fleetlayer's node.yaml (`harnesses:`): a machine whose
  Fleetlayer config lacks `--dangerously-skip-permissions` starts sessions that stop at every permission prompt, even
  though Quietdeck's own `sessions.claude_args` has it. Footgun found testing: resuming a session that never had a
  message fails ("No conversation found" in the tab), and Fleetlayer leaves that tab open. Now: `docs/guides/with-fleetlayer.md`
  ("Starting, resuming and closing sessions"), `crates/quietdeck-node/src/control.rs`.
- **The node's sessions from Fleetlayer's registry.** Where a machine runs Fleetlayer, Quietdeck's node lists its
  sessions from Fleetlayer's `node/sessions` (the same session IDs, tabs and addresses herdr reports, checked side by
  side on the agents VM) and still lets herdr open, close and type into them, so no delivery changes path. Sessions
  still starting (`@<pane>`, `named: false`) and ended ones are left out. Without Fleetlayer, herdr lists them as
  before. Now: `crates/quietdeck-node/src/orchestrator/fleetlayer.rs` (ae06f2f).
- **The Sessions screen from Fleetlayer.** The deck reads `GET /v1/fleet` with its read token, which shows
  every machine, including ones with no Quietdeck node. Fleetlayer keeps ended sessions for only an hour, so the deck
  merges its own rows for history and for machines without Fleetlayer, and hides a running row Fleetlayer no longer
  lists. If Fleetlayer doesn't answer within 3 seconds, the deck shows its own table. Now:
  `crates/quietdeck-server/src/fleet_sessions.rs`.
- ~~**Quietdeck's messages through Fleetlayer.**~~ Written: `docs/guides/with-fleetlayer.md`. On a machine that runs Fleetlayer, add Quietdeck's node to Fleetlayer's
  node.yaml as a plugin (`name: runner`, `command: quietdeck-node`, `args: [fleetlayer-plugin]`,
  `grants: [message.send]`). The runner's forwards and its wake-ups then go through Fleetlayer as
  `plugin:runner@<node>`, the sender access rules name, with an email forward marked as outside data (`untrusted`).
  Without it, or with no Fleetlayer at all (Quietdeck solo on a laptop), the node keeps its own delivery.
  `quietdeck msg send` goes through Fleetlayer's node socket whenever one answers, exactly as `fleetlayer msg send`
  would (Fleetlayer's access rules apply, and replies say `fleetlayer msg send`), and through the deck otherwise. Footgun: a
  Unix socket path must be under about 107 bytes, so a test node's sockets can't live in a deep scratch folder. Now:
  `crates/quietdeck-node/src/fleetlayer.rs` (27 November, the cutover), smoke-tested against a real fleetlayer-node.
- **A server VM for agents.** Login user without sudo, lingering, Tailscale SSH, herdr, the node. Now:
  `docs/drafts/homeserver-guides.md`.
- **Dev servers on a remote machine.** Vite refuses host names it doesn't know (403), and `crypto.randomUUID` exists
  only on HTTPS pages or localhost; use the tailnet's full name and allow it. Now: this conversation (25 November).
- ~~**Reinstalling a launchd agent races.**~~ On Fleetlayer: https://fleetlayer.ai/docs/guides/node-services/. `launchctl bootout` returns before the old job is gone; a `bootstrap`
  straight after fails with "5: Input/output error" and leaves the service down. Wait until `launchctl print
  gui/<uid>/<label>` fails, then bootstrap, retrying a few times. Now: `crates/quietdeck-node/src/service.rs`
  (26 November), and Fleetlayer's `fleetlayer-node/src/service.rs`.
- **Many agents on one GitHub account share one API limit.** `gh run watch` polls every 3 seconds by default, so
  five sessions watching CI used up the account's 5,000 calls an hour, and every session's gh calls failed (HTTP 403)
  for about 35 minutes. Pass `--interval 60`, and check `gh api rate_limit` when gh starts refusing. Now: this entry,
  and the quietdeck tab's memory (27 November).
- **"No route to host" right after installing a new binary on macOS.** A program macOS hasn't seen gets `No route to
  host (os error 65)` for every LAN address until someone allows it under System Settings > Privacy & Security > Local
  Network. An unsigned build from source is a new program every time (the linker's ad hoc signature is the code's
  hash): on 5 December the Mac's node, built at ebcf5b6, stayed off the deck until Nathan approved it. The 27 November
  entry here called it a few harmless seconds, which held only while macOS allowed it without asking. A running process
  also keeps the denial after the switch is turned on, until it restarts (`launchctl kickstart -k
  gui/$(id -u)/com.quietdeck.node`). The fix: `scripts/install-node-from-source` signs both binaries with one identity
  and fixed identifiers (`ai.quietdeck.node`, `ai.quietdeck.cli`), a self-signed certificate in a keychain of its own,
  so codesign never prompts, or `$QUIETDECK_CODESIGN_IDENTITY`. macOS then keeps the permission by that identifier.
  Tested on the Mac on 7 December (sc-9916): the first signed build asked once and Nathan clicked Allow; a second build
  with the same signature connected 0.13 s after it started, with no prompt. Local network privacy also finds a
  program by its Mach-O UUID, which the linker derives from the code: on 5 December a signed build of code an unsigned
  build already had shared that build's UUID, and macOS kept treating it as the old program. So the script links the
  macOS node with `-Wl,-random_uuid`, a fresh UUID each build. Footguns: `security import` needs the older PKCS#12
  algorithms (`openssl pkcs12 -legacy`), and codesign prompts for the key without `set-key-partition-list`.
  Fleetlayer's node does the same with its Developer ID. Now: `scripts/install-node-from-source`, this entry and
  PR #75.
- **Syncing notes, skills and instructions between machines.** Now: `docs/drafts/sync-how-to.md`.
- **Account usage and rotation.** Now: `docs/drafts/account-usage-and-rotation.md`.
- **Building your own frontend on the published API.** The deck's API is published as an OpenAPI 3.1 spec,
  `api/openapi.json` (Apache-2.0, so a frontend can use any licence), served live at `/api/v1/openapi.json`. Every
  route is under `/api/v1`; the old `/api/...` paths answer the same routes for nodes and CLIs already in the field.
  Changes within v1 are additive only (`api/README.md` has the policy). Operations tagged `report` or `presence`
  (`x-quietdeck-ui`) belong to the default web app and can be ignored. How it's kept honest: aide builds the spec from
  the handlers' own types, a test rewrites the file, CI fails if it differs or fails `redocly lint`, and tests fail
  when a route has no summary or isn't in the spec. Footguns: aide documents only routes added with `api_route`
  (plain `route` is invisible, which the test catches); a bare `Path<i64>` gives no path parameter in the spec, so
  paths use named structs (`Path<Id>`); and serde_json's `preserve_order` feature changes key order, so the spec is
  written with every object's keys sorted. Now: `crates/quietdeck-server/src/openapi.rs`, `api/README.md`
  (27 November, the quietdeck api tab). Still open: the API reference page on quietdeck.ai, and Fleetlayer sign-in
  for frontends served from elsewhere.
- **A typed client from the spec, and the two traps it showed.** `clients/typescript` (Apache-2.0) is generated from
  `api/openapi.json` by openapi-typescript over openapi-fetch; CI regenerates it and fails on a diff. Trap 1:
  openapi-typescript 7 makes every field with a `default` required (`defaultNonNullable`), right for answers but
  wrong for requests, so a client had to send every optional field: generate with `--default-non-nullable false`.
  Trap 2: axum answers requests it can't read (bad JSON, wrong content type, bad query) in plain text, so a client's
  error type was `ApiError | string` and `if (error)` didn't narrow; the deck now turns those into `ApiError` JSON
  (`json_errors` in `crates/quietdeck-server/src/openapi.rs`). Both found by building a small third-party frontend
  on the client (`examples/inbox`), which is the test worth repeating for any published API. Now: those files and
  `~/Notes/Agents/quietdeck api/example-frontend-findings.md` (27 November, the quietdeck api tab).
- **Tests that read "now" in a real time zone fail around midnight.** Two summaries tests put activity "30 minutes
  ago" through the engine with the zone set to Pacific/Auckland, and expected today's hour; from 00:00 to 00:30 NZ
  time that activity was yesterday's, so the tests (and main's CI, whose deploy job then skipped) failed every night.
  Fixed by running them in a fixed zone where it's always about noon (`noon_now()` in
  `crates/quietdeck-node/src/summaries/tests.rs`, ccfd523, 28 November, the quietdeck work tab). Anyone writing a
  time test: freeze the clock or pick the zone from the current time; never a real zone with a small offset from now.
- **`gh run list --branch main` lists the Site workflow too.** A watcher that takes the newest run can end up watching
  the site build instead of CI and report success while CI is still running. Filter by `workflowName == "CI"`
  (28 November, the quietdeck work tab). Now: this entry.
- **Documents, Work and the overseer.** How the Work tab is set up: a `work` document written by an overseer agent
  (`quietdeck-server documents-add --slug work --name Work --tab Work --kind work --writer overseer@<node>` in the deck's
  container, or Settings > Documents), the runner's `agent.tabs` listing the overseer, `session` in its eligible list,
  Quietdeck's Fleetlayer plugin with `sessions.query` on each node whose prompts should show and with `session.answer` on the runner's node (Fleetlayer's policy lets only the runner answer, since an answer can approve an action), and
  the deck's `/healthz/overseer` in the uptime checker. Now: the overseer skill (`~/.claude/skills/overseer/SKILL.md`),
  `crates/quietdeck-server/src/overseer.rs`, `crates/quietdeck-types/src/document.rs` (28 November, the quietdeck work
  tab). The quietdeck docs tab is writing docs/work.md and docs/guides/overseer.md.
- **Quietdeck's Fleetlayer plugin restarts with the Fleetlayer node, not with quietdeck-node.** A node-bin rollout
  restarts `quietdeck-node.service`, but the plugin processes Fleetlayer starts keep running the old binary until the
  Fleetlayer node itself restarts: on 28 November nathan's plugin was still on ccfd523 and the runner node's on an
  older one after several rollouts. Fixed in the homeserver repo's Ansible (80aad69d): it restarts a Fleetlayer node
  whose Quietdeck plugin runs anything other than the current version (28 November, homeserver pve and the quietdeck
  tab). Anyone running both: restart the Fleetlayer node after updating Quietdeck, or check the plugin's version.
- **An Executor app whose slug has a hyphen is reached only in bracket form.** `tools.intercom-api.me` fails with
  UnknownTool; `tools["intercom-api"].me` works, through MCP `call` as well as in `execute`. A runner tool path in
  node.yaml must use the bracket form (quote it in YAML). Found setting up Intercom as an inbox (28 November, the
  executor intercom and quietdeck tabs). Now: deploy/node.example.yaml's intercom tools, and this entry.
- **A feed can hand you a record before it's finished.** Fleetlayer keeps a handoff before its new session has
  started and fills in the session ID up to two minutes later, so a reader that moves its cursor past the half-written
  record never sees the session. The deck's reader stops at a handoff without a session that's under five minutes old
  and asks from just before it next time. Found switching handoffs to Fleetlayer (29 November, the quietdeck cutover
  tab). Now: crates/quietdeck-server/src/fleetlayer_handoffs.rs, and the "Moving a session" section of
  docs/guides/with-fleetlayer.md.
- **Leases moved to Fleetlayer.** Leases (a temporary Gmail filter while an agent watches CI, a build slot on a busy
  machine) are a generic primitive, so they belong in Fleetlayer, not in an inbox (Nathan, 28 November: "zero leases
  stay in quietdeck"). The deck's leases, their routes, MCP tools, Settings section and `quietdeck lease` are gone;
  the old routes answer 410 Gone within v1, a new card with a `lease` action is refused, and `deck.yaml`'s `leases`
  section is still read (its `fallback` is now `triage`). Agents ask with `fleetlayer lease acquire gmail-filter
  --payload '{"account": …, "query": …}'`, and the runner makes the Gmail filters match the held leases. Now: the
  fleetlayer repo's `docs/plugins/leases.md`, and `crates/quietdeck-node/src/runner/leases.rs` (`reconcile`) with
  `runner.gmail_filters.fleetlayer` in `docs/configuration.md` (28 November, the quietdeck tab).
- **Holding the agent overnight also held the alerts room.** `runner.quiet_hours` (and, after it, Fleetlayer
  presence's "asleep") stopped every wake-up, so #infrastructure-alerts waited until morning, and the agents that own a
  service couldn't fix it at night. `runner.wake_overnight: [infrastructure-alerts]` now lets such rooms wake the agent
  for their messages alone; everything else still waits for the catch-up. When you pause an agent for the person's
  night, list the rooms that must still get through. Now: `runner.wake_overnight` and `QUIETDECK_FLEETLAYER_PRESENCE`
  in `docs/configuration.md`, a9b1c8b and a378efd (29 November, the quietdeck tab, found by homeserver).
- **A person's answer typed in as theirs is refused until they own the node.** The deck's say route (delegate token,
  `Fleetlayer-Person`) failed on its first live use with 403 "person:nathan may not attach …: people may do only what
  they own", because no node on the control plane had an owner. The deck fell back to its own message without saying
  why. Fix: each node a person's sessions run on is owned by that person on the control plane (homeserver c42c6a41,
  `scripts/setup/fleetlayer-control-state.sh`); the deck's fdb842b waits for a busy session, uses the owner's last
  Fleetlayer sign-in ID, and puts any refusal's reason in the writer's note. Verified 29 Nov: audit 7271–7273,
  "From the Work tab: Yes, restart them" as a typed prompt (the quietdeck tab, with homeserver).
- **A typed Work answer must carry its own question.** Fleetlayer's sc-8000 (73b6b296) names the speaker
  (`From <name> (<where>): `) only in sessions on a node someone else owns; on the person's own machines a say arrives
  exactly as given. The deck relied on Fleetlayer adding "From the Work tab:", so from then on every answer was typed
  as a bare line ("yes - with care"), and the note naming its question came afterwards as a separate message. The
  fleetlayer session, with three questions open, nearly acted on it as the answer to another one (2 Dec 2026). Fix:
  the deck types one line, `From the Work tab, my answer to "<question>": <answer>`, and sends no note after it
  (`typed_answer` in `crates/quietdeck-server/src/reports.rs`, tested by
  `a_typed_answer_carries_its_question_in_the_same_line`). Lesson: a message must say what it's about in itself,
  never in a second message that may arrive later (the quietdeck tab).
- **Retrying a refused act can use up the target's rate limit.** Fleetlayer allows 10 acts a minute on one session,
  counting everyone's and (until fleetlayer changed it on 29 Nov) refused ones too. The deck retried each waiting Work
  answer every 15 seconds on its own, so Nathan's "Push it" got 403 "acted on 10 times in the last minute" and fell
  back to a plain message the session wouldn't act on. Fix: treat a rate-limit refusal like busy, try each session at
  most once a minute, never queue the same answer twice, and tell the writer when the input line has text in it
  (waiting won't clear a draft). `POST /report/answers/retype` types a failed answer in again (within a day; again only if that try wasn't typed in either).
  Rule for anything that retries against Fleetlayer: back off per target, not per item. Now: `pending_says` in
  `crates/quietdeck-server/src/reports.rs`, migration 0027 (29 November, the quietdeck tab, found by the overseer).
- **Approve All must never sweep up an action that's hard to undo.** On 29 Nov a press of Work's Approve All approved
  every Default on the page, and three of those were session cards the overseer had left there. One of them closed the
  security session, which Nathan never closes. Approve All's 3-second undo window is too short to read what it took. Fix:
  Approve All on Work skips any card that closes a session ("closing a session needs its own ✓"), and the overseer
  never puts a close card for a long-running session in a Default. Found from the deck's hourly backup: one batch of
  three decisions, then "Cleared the FYI list" 8 ms later, which is Approve All's footprint. Now: `ops::approve_report`
  (29 November, the quietdeck tab, found by the overseer).
- **A message refused during a deploy must be retried, not left waiting.** Nathan's Inbox chat message to triage
  went at 10:22:53 on 29 Nov, 10 seconds after a new deck pod started and before it had seen triage's session. The
  deck called triage "offline" and left the message for `quietdeck report answers`, which triage never ran because
  nothing told it to. The page said "it gets this when it's next online", but triage was online the whole time. Fix:
  the deck retries every minute to tell the agent its messages are waiting, until it gets through. Rule: anything
  that queues for later needs something that retries or tells the recipient. Now: `reports::nudge_waiting_answers`,
  migration 0029 (29 November, the quietdeck tab, reported through triage, logs from homeserver pve).
  The page's words blamed the agent and gave him nothing to do; since 9 December (sc-11156) it says "Not delivered
  yet, trying again…" with Send again, which tells the agent at once (`send_again.rs`). Rule: a message that's waiting
  says what the deck is doing about it and offers the one thing he can do, never a guess at the other side's state.
- **An alerts room that wakes an agent twice per message.** Triage heard each Infrastructure Alerts message twice:
  once as a Fleetlayer `matrix.message` channel event and once as the runner's "New messages: 1 in …" nudge, and a
  seven-container flap gave about twenty wake-ups. Fix: the runner waits five seconds after the deck says messages
  arrived, so a burst is one wake-up (`runner::MESSAGES_SETTLE`); the raw channel delivery to triage is Fleetlayer's
  to drop, since the runner's nudge is the one that holds while the person reads and batches overnight. Rule: one
  room, one path to an agent (30 November, the quietdeck tab, reported by triage). Before the fallback went, the path
  got an end-to-end check: Alertmanager's Watchdog goes to #alert-heartbeat, the deck reads it like an alert
  (QUIETDECK_ALERT_HEARTBEAT_CHANNEL) and pushes a Gatus heartbeat with `/healthz/runners`' verdict, which now
  includes the event log being unreadable and the runner's wake-ups not reaching triage (c45b071; homeserver's Gatus
  Cron Jobs / Alert Path, 65-minute window).
- **SQLite in WAL mode: a transaction that reads and then writes can fail at once.** Triage's `quietdeck report set`
  got "internal error" while the runner was writing: `database is locked (code: 517)`, SQLITE_BUSY_SNAPSHOT. A
  deferred `BEGIN` takes a read snapshot at its first SELECT; when another connection commits before its first write,
  the write fails immediately, and busy_timeout never retries that. Fix: every write transaction opens with
  `BEGIN IMMEDIATE` (`db::write_tx`), which takes the write lock up front so a busy database is waited for. The test
  `a_write_transaction_that_reads_first_waits_instead_of_failing` fails with a plain `BEGIN` (30 November, the
  quietdeck tab; diagnosis from homeserver pve's Loki search).
- **Solo on a machine that already runs a node took over the node's socket.** Testing a release, `quietdeck-solo run`
  in a scratch HOME on the agents VM still bound `$XDG_RUNTIME_DIR/quietdeck/node.sock`, deleting the live node's
  socket first, so every session's `quietdeck` command reached the test copy ("the deck doesn't know a session
  running in shell@solo") until the node restarted. A node now refuses to start when another answers on its socket,
  and names `QUIETDECK_NODE_SOCKET` (7fa8c85, test `a_second_node_leaves_a_live_socket_alone`). To try solo next to a
  node, give it its own socket, with a short path: a Unix socket path over about 100 bytes fails with "path must be
  shorter than SUN_LEN" (1 December, the quietdeck tab).
- **Retiring a config section without breaking older node.yaml files.** Quietdeck's own Matrix reader is gone
  (sc-8211): rooms reach the deck only through Fleetlayer's Matrix plugin (QUIETDECK_FLEETLAYER_ROOM_CHANNELS) and the
  Watchdog through QUIETDECK_ALERT_HEARTBEAT_CHANNEL. `NodeConfig` refuses unknown keys, so deleting the `matrix:`
  field would have stopped every node whose node.yaml still had the section. It stays as `Option<IgnoredAny>` and the
  node logs a warning naming the replacement (test `an_old_matrix_section_still_loads_and_is_ignored`). The reader went
  only after a real alert logged `room messages from Fleetlayer read=1` on the Fleetlayer path. Docs:
  `docs/guides/matrix-source.md` now describes the Fleetlayer path (1 December, the quietdeck features tab).
- **A site's favicon set, not just an SVG.** quietdeck.ai had only /favicon.svg, so /favicon.ico and
  /apple-touch-icon.png 404'd (iOS home screen, older Safari, tools that fetch /favicon.ico). The set now comes from the
  RealFaviconGenerator CLI (`npx realfavicon generate site/public/favicon.svg site/favicon-settings.json <markups.json>
  <dir>`): touch and manifest icons get an opaque background, since iOS fills transparency with black. Footgun:
  Starlight's `favicon` option renders the SVG as `rel="shortcut icon"`, so the docs head links the .ico as
  `rel="icon"` to avoid two shortcut icons (sc-8250, 1 December, the quietdeck features tab).
- **Retiring a deck port and its env without breaking a deployment.** The deck's own webhooks are gone (sc-8207):
  Fleetlayer's endpoints receive them, and the deck only counts their channels for triage's wake-up
  (QUIETDECK_FLEETLAYER_HANDLED_CHANNELS, `channel=owner`, owner optional). Footguns handled: QUIETDECK_HOOKS_LISTEN
  had a default, so "warn when set" needed it to become an Option, or every deck (and solo) would have warned; the env
  keys stay accepted (hidden) so an old Helm values file still starts the deck; the four `/api/v1/hooks` routes stay
  in the spec as deprecated and answer 410 Gone with the pointer, like the leases routes, so v1 stays additive. The
  deployment must drop the 8081 Service, probe and tunnel ingress in the same rollout (1 December, the quietdeck
  features tab).
- **Retiring a module whose helpers something else borrowed.** The node's summaries module is gone (sc-8259):
  Fleetlayer's summaries plugin writes summaries, the deck's store, who-has and the Fleetlayer feed stay, and the
  catch-up falls back to Fleetlayer as before. The footgun: the transcript viewer imported the module's noise filter
  and tool-line helpers (`summaries::transcript`), so deleting the folder would have broken it; those moved to
  `crates/quietdeck-node/src/transcript.rs`. node.yaml's `summaries:` key stays accepted, warning only when it turns
  summaries on, since every live node had `enabled: false` and a warning on each would be noise (1 December, the
  quietdeck features tab).
- **A message's send time isn't when its session reads it.** The overseer watch took a status-board check-in for the
  person's answer: the check-in reached the session late (queued while it worked, or through a slow node), so its turn
  started outside the two minutes after the deck sent it, and Fleetlayer had no turn signal to say what began it.
  Fix (sc-8245): a check-in the session hasn't answered on the board yet explains a turn for up to 30 minutes
  (`board::ANSWERING_CHECKIN_LATE`, only for "started working again"; the worked marking keeps the strict two minutes,
  or the person's real work after a check-in would never make the next idle news), and where Fleetlayer's turn exists it decides first: the person typing wakes the
  overseer even right after a check-in, and the deck's own message while a check-in is owed is that check-in
  (`overseer::person_started`). Tests in overseer.rs (1 December, the quietdeck features tab).
- **Reading Gmail from a command-line tool: the Google Cloud OAuth client nobody mentions (9 Dec 2026, sc-11179,
  sc-11180).** A stranger following solo's guide met gog's Google Cloud step only in gog's error: a project, the
  consent screen, the Gmail API, a Desktop OAuth client and its JSON, 15 to 30 minutes the first time. Footguns: an
  External app left in Testing gets refresh tokens that expire after seven days, so the agent loses Gmail every week
  (publish the app on its Audience page; this doesn't send it for review, and an existing sign-in needs
  `gog auth add … --force-consent` once); the consent page warns the app is unverified, since it's your own; gog moved
  from steipete/gogcli to openclaw/gogcli. And `quietdeck-solo install` in a container (no systemd user session)
  failed with a bare "No such file or directory": it now names systemctl and points at `quietdeck-solo run`. Tested:
  the steps against gog's README, quickstart and command reference; a unit test for the message. Now: docs/solo.md
  ("Sign gog in to your mail"), crates/quietdeck-solo/src/service.rs. Open: nobody has walked the Console steps on a
  fresh Google account since; Google's Personal mode (one page, no consent screen, no expiry, one account per client)
  may be shorter for a single account.

## Building Quietdeck while docspring-dev is down, and the phone app's build footguns

When docspring-dev is short of memory, Fleetlayer's leases mark it down and `scripts/on-dev` couldn't take a slot
("couldn't take a light build slot"); Fleetlayer's own on-dev overflows to its rented build boxes, Quietdeck's had no
way to. Now `QUIETDECK_DEV_HOST=<ssh host> QUIETDECK_DEV_SLOT=<lease kind> scripts/on-dev …` builds on another box
with that box's slot (`QUIETDECK_DEV_HOST=root@62.238.47.181 QUIETDECK_DEV_SLOT=agents-build-2`; the hosts are in
fleetlayer's `.dev-host`). Found building the phone app (sc-9230), 4 December. Where it lives: `scripts/on-dev`'s
header.

The phone app's first CI run failed on Maven Central answering the runner HTTP 429 with nothing cached yet (Fleetlayer
met the same): rerunning the failed job got through, and the Gradle cache keeps later runs off Maven Central. Building
iOS and putting it on Nathan's phone, from the session that built Fleetlayer's app: plain `xcodebuild` (archive, then
`-exportArchive` with `method=app-store-connect` and `destination=upload` for TestFlight, run with
`PATH=/usr/bin:/bin:/usr/sbin:/sbin` since Homebrew's rsync breaks the export), the DocSpring team on the command line
and never in the repository, automatic signing; Nathan installs Release builds straight to his phone
(`xcrun devicectl device install app`) rather than through TestFlight. Where it lives: `apps/mobile/README.md`, and
fleetlayer's `docs/guides/phone-app.md`.

A footgun in Kotlin Multiplatform with Ktor: on iOS, Ktor's Darwin engine runs a streaming response's block on
Dispatchers.IO, so a plain `flow { }` that emits from inside `execute { }` fails with "Flow invariant is violated" (the
JVM and Android tests pass, only the iOS simulator's fail). Emit from a `channelFlow { send(…) }` instead. Found in
the phone app's event stream (a57728d, 4 December), from the iOS test report Mobile CI uploads when a test fails.
Where it lives: `apps/mobile/shared/.../core/DeckClient.kt` (`events()`) and its comment.

A footgun on iOS: an app's first request to a deck on the local network (a `.local` name, a LAN address, a tailnet
address) waits on the Local Network permission prompt, and until the person answers it fails with
NSURLErrorNotConnectedToInternet (-1009), as though the phone were offline. Without NSLocalNetworkUsageDescription
in Info.plist the prompt never shows. The phone app now sets that key and retries a -1009 quietly for up to two
minutes while the person answers (`patiently` in `core/DeckClient.kt`, `offline()` in `iosMain`). The window shows a
plain sentence, never an NSError dump. Where it lives: `apps/mobile/iosApp/project.yml`, `core/DeckClient.kt`
(4 December, sc-9230).

A pattern worth a guide: signing a phone app in to a self-hosted server through the browser, safely and without a
second tap. First the app checks the address really is a deck (`GET /.well-known/quietdeck`, which names the
service and its API version), so a typo fails before a browser opens. Then it sends a PKCE challenge (S256) with the
sign-in page's address, the page posts it with the one-time code and goes straight back to the app, and the
deck gives the phone's token only for the matching verifier. A code that another app catches on the way back is
worthless to it. Where it lives: `docs/api.md` (the phone scheme), `crates/quietdeck-server/src/passkeys.rs`
(`phone_code`, `phone_token`), `web/src/screens/Phone.tsx`, and `app/AppModel.kt` `signIn` (4 December, sc-9230).

A footgun in GitHub Actions with Gradle: actions/cache never saves again after an exact key hit. A dependency added
in a build file, with the key hashing only `libs.versions.toml`, is therefore downloaded from Maven Central on every
run, and Maven Central answers GitHub's busy runners with HTTP 429. Mobile CI failed twice on that (main, d919441).
The fix: the key hashes the build files too, Google's mirror of Maven Central comes first in `settings.gradle.kts`,
and the retry no longer passes `--refresh-dependencies` (which fetches everything again). Where it lives:
`.github/workflows/mobile.yml` and `apps/mobile/settings.gradle.kts` (2809947). One more trap there: the save step
hashes the key again after the job, and a `**` glob over a folder a Docker container wrote (root-owned build
folders) fails with "Fail to hash files", so the build files are named one by one (bf43399).

A footgun with build slots: `fleetlayer-dev-slot` defaulted to a lease kind called `build-server` after that kind was
gone (the kinds are named after their boxes now: `docspring-dev`, `agents-build-N`), and every script relying on the
default failed with "couldn't take a heavy build slot". Fleetlayer's aea91f75 makes the default the `build` pool, but
the pool can grant a slot on any box. A script that connects to one fixed host must ask for that host's own kind:
`scripts/on-dev` names `docspring-dev` unless `QUIETDECK_DEV_SLOT` says otherwise. Where it lives: `scripts/on-dev`
(4 December).

A footgun in Kotlin builds: after a class moves or changes shape (the phone app's `Tab` gained members), Kotlin's
incremental compilation can fail with "The following FqNames can't be derived from DirtyData.dirtyLookupSymbols".
The code is fine. `scripts/on-dev kmp test -Pkotlin.incremental=false` builds it whole once, and the next ordinary
build works again (4 December, sc-9230).
- **Closing a session can lose what the person was typing.** Fleetlayer's `node/session_close` now refuses when the
  session's input line holds text typed and not sent (`data.reason: "draft"`, the message quotes it), unless
  `discardDraft: true`. Quietdeck passes the refusal through marked `unsent draft: ` (`DRAFT_REFUSED`); the runner's
  and the overseer's closes never discard, so the close card fails with the draft named, and the web app shows it on
  Work and on the card with "Close anyway (discard the draft)" (POST /api/sessions/close `{discard_draft: true}`, the
  owner only) and "Keep it open" (dismisses the card). Tests: control.rs (node and deck), e2e/draft-close.spec.ts
  (sc-9342, 4 December, the quietdeck features tab).
- **Stop and typing failed on machines without herdr.** On the tmux boxes (agents-box-2, cigen-agents), the deck's
  Stop and the node's fallback for the deck's words (a Codex session, or a Claude session with no messaging socket)
  went to herdr, which isn't there. The node now sends both to the machine's own Fleetlayer node when its socket
  answers: `node/session_interrupt`, and `_fleetlayer.dev/message/send` from "Quietdeck" to a session on that same
  node. A same-node send is delivered locally, never through the control plane, so it carries no outside-data mark,
  even on a node in Fleetlayer's untrusted group (the fleetlayer coordinator, from its code). Never send the deck's
  words through another node's socket: the control plane would mark them. Herdr stays the fallback where Fleetlayer
  doesn't run. Where it lives: `crates/quietdeck-node/src/orchestrator/fleetlayer.rs` and its tests (sc-9346,
  5 December).

- **A session's name is its tab, where Fleetlayer runs (sc-9586, 5 Dec 2026).** Fleetlayer has one name per session,
  its tab: addresses (`tab@node`), messages, policy rules and resumes all go by it, and its coordinator won't add a
  second name. The deck's start used to hand a start named apart from its tab to herdr, which failed on machines with
  no herdr (tmux boxes) and elsewhere made a session Fleetlayer knew by another name. The node now refuses that start
  where Fleetlayer's node answers ("start it with the tab named …"); herdr still honours the name on machines without
  Fleetlayer. Lives in `crates/quietdeck-node/src/control.rs` (`named_apart_from_its_tab`). Tested by
  `a_start_named_apart_from_its_tab_is_refused_where_fleetlayer_answers`, against a fake Fleetlayer socket and a
  missing one. Open: nothing; no Quietdeck client sets a separate name.

- **Nothing gets dropped: due tasks are checked against Work (sc-9098, 5 Dec 2026).** Bills triage added to Nathan's
  Tasks sat unseen for two weeks: the deadline was only in the title, and nothing compared the board with what Work
  showed. Now a task card can carry `due` (the runner sets the story's deadline, at noon in `runner.timezone`), and
  `runner.due_watch` lists the board hourly; the deck tells Work's writer about any overdue or due-soon task not on Work,
  and `/healthz/overseer` names apart a task off Work for 2 hours and a list that stopped coming. The deck holds no
  tracker credentials, so the runner (which has them) lists and the deck compares. Lives in
  `crates/quietdeck-node/src/runner/due.rs`, `crates/quietdeck-server/src/due.rs`, docs/configuration.md. Tested by
  `overdue_due_soon_and_bills_count_and_nothing_done_or_far_off_does`, `a_list_reads_at_the_top_or_under_data` and
  `a_due_task_missing_from_work_is_tracked_until_it_appears_and_a_stale_list_shows_apart`. Open: the triage runner's
  node.yaml needs `due_watch` and the task tools' `deadline` input once the node-bin is out.
- **rustfmt with no rustfmt on the VM.** `scripts/on-dev fmt` only checks. To apply it, run `cargo fmt --all` in the
  synced checkout on docspring-dev (`/opt/code/quietdeck/checkouts/<worktree>`, cargo in `~/.cargo/bin`) and rsync the
  changed files back.

- **Formatting in a hook, lints in one script (sc-9617, 5 Dec 2026).** Nathan's rule: formatters fix in a pre-commit
  hook (lefthook, `stage_fixed`), CI never fails on formatting. On a machine with no Rust toolchain, `scripts/fmt-rust`
  sends the staged files to docspring-dev in a tar and formats them there, so nothing is built locally; when that
  host is unreachable it says to retry or `LEFTHOOK_EXCLUDE=rustfmt`. Generated files (ts-rs types, the client's
  schema) are excluded from oxfmt, or CI's "up to date" checks would fail. Lints run through one script
  (`scripts/lint`: actionlint, zizmor, typos, Betterleaks) called by the pre-push hook and CI, with tools pinned in
  `mise.toml`; adapted from Fleetlayer's. Tested: a misformatted line fixed at commit, an unparsable file stopping the
  commit, `scripts/lint` passing after the fixes (actions pinned by pinact, persist-credentials off, release
  permissions per job, false positives listed with reasons). Open: the remaining checklist items in sc-9617.

- **Dependency audits that fail on stale ignores (sc-9617, 5 Dec 2026).** cargo-deny (`deny.toml`, from Fleetlayer's)
  found four real advisories on its first run: three fixed by `cargo update -p` (libsqlite3-sys's bundled SQLite,
  curve25519-dalek's AVX-512 backend, a yanked pin-project-lite) and two with no fix yet in the RustCrypto 0.13 line
  that browser push pins (rsa's Marvin attack, never used since VAPID signs with ES256; crypto-bigint 0.5 timing),
  ignored with reasons and a date, and `unused-ignored-advisory = "deny"` so the ignores fail once Dependabot's update
  removes them. The site's form-data CRLF advisory came through starlight-openapi; an npm override to 4.0.6 fixed it
  without the breaking downgrade `npm audit fix --force` proposed. cargo-deny has no binary on docspring-dev: its
  release tarball run from a scratch folder there did the first check. Tested: `cargo deny check` clean after the
  changes, `scripts/lint` passing. Open: the rest of sc-9617's list.

- **Base images by digest, a Trivy gate with expiring exceptions (sc-9617, 5 Dec 2026).** The deck's three base images
  are pinned `tag@sha256:…` (digests read from the registries' HTTP API with curl, no docker needed); the mobile
  image's FROM is built from build args, so its digest is a `JDK_DIGEST` line in `kmp-versions.env`. Dependabot moves
  the digests but not Rust's or Node's versions, which live in rust-toolchain.toml and .node-version too: its first
  docker PR bumped the image to rust 1.100 while the toolchain file would have installed 1.99.1 on top. Trivy's
  licence scan flags the base image's GPL system libraries as HIGH ("restricted"), so only CRITICAL ("forbidden":
  AGPL and the like) fails; the vulnerability scan fails on fixable HIGH/CRITICAL, and its first finding (libssl3 in
  distroless, a library the rustls-only deck never loads) is ignored in `.trivyignore.yaml` with `expired_at`.
  hadolint: apt version pins ignored (the digest pins the base), DL4006 ignored where `yes |` would trip pipefail.
  Also: a hand-pinned version newer than 7 days stops Dependabot's npm run outright (oxfmt 0.81.0). Tested: hadolint
  clean, Trivy run against distroless with and without the ignore. Open: the first CI run of the scan on the built
  image.

- **A PR that changes workflows can't be merged with gh (sc-9617, 5 Dec 2026).** `gh pr merge` on Dependabot's
  actions PR failed with "refusing to allow an OAuth App to create or update workflow … without `workflow` scope": the
  gh sign-in's token has `repo` but not `workflow`, and GitHub checks that on the API path only. Git over SSH isn't
  limited that way, so such a PR is squashed onto main locally (`git merge --squash`, commit, `git push origin
  HEAD:main`) and closed with a note; every Dependabot github-actions PR needs this route. The release workflow, which
  only runs on a tag, got a `workflow_dispatch` dry run (build, attest, upload; no publish or install) so an actions
  bump can be tested before the next release. Tested: #29 landed as c9dac10 this way; the dry run on main is its first
  run. Open: nothing. Adding `workflow` to gh's OAuth sign-in (`gh auth refresh -s workflow`) needs the person's browser
  consent and gains nothing git doesn't already do, so it's left as is.

- **Retry only what never ran; bundles name their newest message anywhere (sc-9714, 5 Dec 2026).** Executor answers a
  call whose app's tools didn't load in time with HTTP 504 and "Retryable (unchanged call): yes. Phase: discover": the
  tool was never called, so sending it again is safe even for writes. Other 502/504s may come after the tool ran, so
  the runner still never retries them. Also, a card that bundles several email threads may name the newest message of
  the whole bundle as `last_message_ref`, from a thread other than its own: comparing the card's own thread against it
  handed back every such card as "newer message in thread". And agents name boards as the deck shows them
  ("Infrastructure") while config keys are lower case. Tested: a test per bug, each failing on the old code (run
  against origin/main's files) and passing with the fix. Open: nothing.

- **A spelling fixer rewrote a real identifier (sc-9617, 5 Dec 2026).** `typos -w`, run over the repo when typos
  came in (#26), changed `udid` to `uuid` in mobile.yml. simctl's JSON names the simulator's ID `.udid`, so jq
  matched nothing, the iOS version came out empty, and every iOS screenshot since uploaded to VisualCI under
  `ios-/iphone-17-pro`, showing all 12 as removed and 14 as added, without any step failing. Fix: `udid` back,
  allowed in `_typos.toml` with its reason, and the step now fails when the version is empty. Lessons: review a
  spell-fixer's first full pass word by word (identifiers, field names and API terms are its blind spot), and make
  every value a later step depends on fail loudly when empty. Tested: actionlint and typos clean; the next main iOS
  build uploading as ios-26.2 again is the end-to-end check. Open: nothing.

- **Rationing lint suppressions with a grep gate (sc-9617, 5 Dec 2026).** `scripts/check-suppressions` finds every
  way of switching a lint off (Rust's `#[allow]`/`#[expect]`, oxlint and eslint disables, `@ts-ignore`, ShellCheck
  and hadolint directives, Kotlin's `@Suppress`, inline typos and Betterleaks allows), wants a reason with each, and
  caps each file at the count `.lint-suppressions` grants, so a new one shows up in review as a ledger line; a
  removed one must leave the ledger too. Two things it caught on the first run: two `biome-ignore` directives had
  outlived Biome itself and silenced nothing, and a "comment on the line above" rule let a bare `#[allow]` pass
  under its function's `///` doc comment, so Rust's now need `reason = "…"` in the attribute, which clippy's
  `allow_attributes_without_reason` also enforces. Tested: a bare `@ts-ignore`, an unledgered one with a reason, and
  a reasonless `#[allow]` each fail; the tree passes. Open: nothing.

- **TypeScript 7 breaks code generators that use the compiler API (sc-9691, 6 Dec 2026).** TypeScript 7's native
  compiler ships no JavaScript compiler API, so openapi-typescript 7.13.0 (the latest, peer `typescript ^5.x`)
  crashes at load on `ts.factory.createKeywordTypeNode` once the package's `typescript` is 7. A pnpm override
  (`"openapi-typescript>typescript": "5.9.3"`) doesn't help, since overrides don't reach peer dependencies: pnpm
  still resolved the peer to the root's 7.0.2. What works: keep `typescript` at 5 for the generator, add TypeScript 7
  under an alias (`"typescript-7": "npm:typescript@7.0.2"`), and type-check with
  `node node_modules/typescript-7/bin/tsc --noEmit`. Dependabot already ignores TypeScript majors, so the 5 stays.
  Tested: the generated schema.ts was unchanged and type-checks under 7, and a planted type error fails. Now:
  clients/typescript/package.json, and AGENTS.md's formatting section. Open: drop the alias once openapi-typescript
  supports TypeScript 7.

- **Node 25 and later images ship no corepack (sc-9691, 6 Dec 2026).** Moving the deck's Dockerfile from
  `node:24` to `node:26` failed CI's image job at `RUN corepack enable` with exit 127; the web job still passed,
  because it installs pnpm with pnpm/action-setup, so only the image build found it. Fix: install pnpm at the version
  `package.json`'s `packageManager` names, its one source:
  `RUN npm install -g "$(node -p 'require("./package.json").packageManager')"`. hadolint's DL3016 can't see a version
  inside `$(…)`, so the line carries a reasoned `# hadolint ignore=DL3016`, rationed in `.lint-suppressions`. Tested:
  the full image built on the build host (Node 26.13.1, Rust 1.100.1) and its binary ran. Now: deploy/Dockerfile.
  Open: nothing.

- **On iOS, Kotlin/Native's Regex is slow to build: never construct one in a loop, or parse on the main thread (6 Dec
  2026).** The phone's report parser built four `Regex` objects for every character of a line, plus a `substring` of
  the rest of the line each time, and ran on the main thread on every change the deck sent. Focus did all of that again
  for every report. While an Approve All ran, the deck sent changes constantly and the UI froze between frames. On the
  JVM it went unnoticed, since `java.util.regex` builds a short pattern in microseconds. Fix: compile every pattern
  once. Scan inline text in one pass, copying runs of ordinary characters and trying a pattern (`Regex.matchAt`) only
  at its own first character. Parse in the model on `Dispatchers.Default`, cached by the Markdown, so a card changing
  state reads nothing again. Screens draw what the model parsed and never parse themselves. Also: each screen collects
  only its own document (`map { it[doc] }.distinctUntilChanged { a, b -> a === b }`, never a deep compare on the main
  thread), and state that changes often (a loading spinner) is collected where it's shown, not at the top of the
  shell. Tested: the JVM and Android host suites (a long line read in one pass, a report read once per text, Approving
  lasting until the undo window is on screen). Now: apps/mobile/shared/.../core/ReportText.kt and app/Parsed.kt.
  Open: Instruments traces on the iOS simulator before and after the change (fleetlayer mobile).
- **Sharing a small browser module between projects without publishing it to npm (7 Dec 2026).** The tab badge (the
  count on the tab's icon) moved to Fleetlayer as `@fleetlayer/tab-badge` (crates/fleetlayer-tab-badge there), so
  both projects draw it from one copy. Solved: the web app takes it as a pnpm git dependency on that folder, pinned to
  a commit (`github:fleetlayer/fleetlayer#<sha>&path:crates/fleetlayer-tab-badge`); a Rust service serves the same
  file through `include_str!`. Footguns: Dependabot doesn't bump a git dependency (bump the commit by hand when the
  module changes), and pnpm fetches the whole repository's tarball for it. Tested: the old component and the module
  give byte-identical PNGs in Chromium for 1, 7, 12, 42, 88, 99 and 99+. Now: web/package.json, the module's README.
- **Replacing every native `<select>` with a designed dropdown, and a lint that keeps it that way (8 Dec 2026,
  sc-11008).** Nathan banned the browser's own select in all his products: next to an input and a button it's shorter,
  with its chevron jammed against the edge. Solved: one `Select` (web/src/components/ui/select.tsx) on Radix Select,
  its trigger built from the inputs' own field class at the Input/Button heights, with the list styled like the
  action menu. Footguns: Radix reserves the value `""` for "nothing chosen", so a real "Choose…" or "any" option
  needs a stand-in value (the component maps it); Playwright's `selectOption` and `toHaveValue` only work on a native
  select, so a test opens the combobox and clicks the option, with `exact: true` (a name of "5 seconds" also matches
  "15 seconds"); oxlint's `react/forbid-elements` would have been the natural lint, but it needs oxlint's react
  plugin, which switches on its other rules too, and oxlint doesn't read Astro or HTML markup, so the lint is a
  `git grep` in `scripts/lint select`. Tested: screenshots of Settings in light and dark (trigger, open list,
  keyboard), the lint failing on a probe file, and CI's e2e. Now: AGENTS.md ("Dropdowns"), scripts/lint.
- **Moving an agent's questions out of a status document into Fleetlayer (8 Dec 2026, sc-11232).** Nathan: "questions
  is a fleetlayer feature, not a quietdeck one." Work had grown its own question machinery: panels with `session=`
  (the deck typed his answer into that session as his own words through a delegate token, with a retry queue and a
  retype route), `thread=` asks answered when he sent mail on a thread, and Done/Later tick-offs. Solved: every
  question now goes through `fleetlayer ask` and its Questions page, the overseer writes Work as status only, and the
  deck lost about 700 lines of answer-typing code. Footgun: two status features (the overseer watch's "started working
  again" and the Parked part) had quietly been reading `session="…"` out of the panels, so they stopped working the
  day the panels went. The fix was an explicit, non-interactive marker, `<Session name="tab@node"/>`, that the deck
  shows as the session's name with its menu. Lesson: when a document's controls go, look for anything else that was
  reading their attributes. Tested: the watch's test on a `<Session>` line, the types' parser test, the phone's parser
  test, the Work screenshots. Now: docs/work.md, skills/overseer/SKILL.md. Removed since:
  `QUIETDECK_FLEETLAYER_DELEGATE_TOKEN` and its token (revoked 9 December, setting removed in sc-11269).

**A web app on a phone's Home Screen that zooms and bounces** (sc-11158, 9 December). Nathan: it "zooms in and out a
bit, look and feel is a bit off". iOS zooms the page into any text box under 16 px when it takes focus (the deck's are
13 and 15 px), and a standalone app has no address bar to reset it; the page also rubber-banded past its ends. Fix:
on touch screens (`@media (pointer: coarse)`) text boxes are 16 px (`--text-field-touch`, outside Tailwind's layers
so it beats a box's own `text-sm`), `overscroll-behavior: none` on the page, `interactive-widget=resizes-content` so
Android's keyboard pushes the bottom bar up, and the apple-mobile-web-app meta tags. Pinch zoom stays: never
`maximum-scale` or `user-scalable=no`. Tested: VisualCI's 390 screens differ only in their text boxes; not yet on an
iPhone. Where it lives: `web/src/app.css`, `web/index.html`.

- **Carrying out a batch of approved mail actions quickly without losing per-action results (9 Dec 2026, sc-11154).**
  After Approve All the runner archived one thread at a time (a thread read for the freshness check, then a change),
  and the person watching Gmail thought it had stopped. Solved: the thread reads, and every card whose actions are all
  simple label changes (archive, mark read, label, not spam), go 8 at a time, while forwards and session starts still
  run one at a time in order; each card still starts its actions with the deck and reports its own results. Footguns:
  Gmail's `batchModify` (gog's `gmail batch modify`) takes message IDs, not threads, so it would miss a message that
  arrived after the check, and it fails as a whole, so one bad thread can't fail alone; gog's multi-ID thread commands
  (`gmail archive --thread`, `gmail labels modify`) loop over the threads in turn, no faster than separate calls; and
  the Executor backend holds one MCP connection under a lock, so its calls still run one at a time. Tested: a
  stand-in backend at 300 ms a call on a paused clock (10 archives: see the commit), a failing archive failing alone,
  forwards keeping their order. Now: crates/quietdeck-node/src/runner/carry.rs. Open: Executor calls side by side.

- **Guarding an agent-written document against a broken edit (9 Dec 2026, sc-11082).** On 8 Dec a bug in the
  overseer's edit script published Work v1564 cut from about 210 lines to 19, and the deck kept only the live text, so
  three edits had to be redone by hand. Solved: every version of a report is kept (48 hours, and at least the last
  200), readable with `quietdeck report show --version N`; and an edit that takes out more than 60% of a document of
  20 lines or more, or every heading, is refused with both counts unless it says `--allow-shrink` (on every page but
  the Inbox, which loses most of its items whenever the person archives a batch in Gmail). Footgun: the
  request type refuses unknown fields, so the new flag is left out of the JSON when false, or every newer CLI would
  fail against an older deck. Tested: the deck's tests for versions, pruning, the refusal, allow_shrink, small
  documents and the FYI clear. Now: crates/quietdeck-server/src/reports/history.rs, skills/overseer/SKILL.md.

- **A check that only runs after the merge, when the fix it asks for is no longer allowed (9 Dec 2026, sc-11369).**
  PR #84 added migration 0034, which drops a table. Every check on the pull request passed; after the merge, main's
  deploy job stopped it ("split it: add now, remove in a later deploy"). By then it couldn't be split, because
  check-migrations forbids editing or removing a migration that's on main, so the only way through was an empty commit
  carrying the override marker (1a3dc03). Solved: the drop and rename check moved into `scripts/check-migrations`, and
  the pull request's Lint runs it on the migrations the branch adds since its merge base, so the split can still happen
  before the merge; the deploy job calls the same script (`--destructive <deployed> <commit>`), so there's one copy.
  The marker counts only in the branch's commit messages, as at deploy; the failure says to add a commit carrying it
  and why (`git commit --allow-empty` works). Footguns: a first version also accepted the pull request's body, but the
  repo's squash merge builds its message from the commits, so a marker only in the body passed the pull request and
  still stopped the deploy, the same trap again: the check before the merge must accept exactly what the one after it
  does. A commit that merely quotes the marker (in a message about the check) counts as an override for everything
  deployed with it, so write about it without the literal string. And `git log | grep -q` under `pipefail` fails on a
  match, because grep exits early and git log dies of SIGPIPE. Tested: a throwaway branch with a DROP migration failed
  without the marker and passed with it in a commit, main's migrations pass, and the deploy mode fails 0034 from f833b59 to 6bdd203 and
  passes it to 1a3dc03, as the deploy job did. Now: `scripts/check-migrations`, `.github/workflows/lint.yml`, ci.yml's
  deploy job. The general lesson: give every check that can only be fixed before a merge a run on the pull request.

- **A slow dependency isn't a down one (9 Dec 2026, sc-12054).** For four minutes the home server's disk was saturated,
  Fleetlayer's `GET /v1/fleet` overran the deck's 3-second limit, and the Sessions screen fell back to the deck's own
  table, which marked all ten sessions of a node the deck had no link to "[node offline]"; sends to them were refused
  the same way, though Fleetlayer held the node's link throughout. Solved: the deck keeps Fleetlayer's last good fleet
  and serves it, up to 5 minutes old, while Fleetlayer is slow or failing; and a send no longer checks the deck's own
  link before Fleetlayer has had its say. The general lesson: when a dependency times out, show its last answer and how
  old it is, rather than a fallback that answers a different question. Tested: the deck's tests for a slow fleet (its
  nodes stay online, a fleet over 5 minutes old isn't served) and a send through Fleetlayer to a node the deck's hub
  doesn't have. Open: messages between sessions still go only through the node's own link. Now:
  `crates/quietdeck-server/src/fleetlayer.rs` (`recent_fleet`), `relay.rs`.

- **A planned restart shouldn't page anyone (11 Dec 2026).** Executor's nightly backup stops it for about a minute at
  14:30 UTC. The runner's mail check failed with a 503 for both accounts, and the deck pushed a failed alert-path
  heartbeat on that single error. Gatus alerted 10 minutes later, though the next check worked. Solved: the deck
  remembers since when a node's mail checks have reported an error. That error becomes a problem in
  `/healthz/runners`, and so in the heartbeat, only once it has lasted 5 minutes with no clean check between. The
  problem then says since when. The general lesson: a health check that reads through another service should outlast
  that service's planned restarts before it fails, and still fail at its next run when the outage is real. Tested: the
  deck's health test, which covers an error 2 minutes old (not a problem), 5 minutes old (a problem), and a clean
  check that resets the clock. Now: `crates/quietdeck-server/src/health.rs` (`record`, `MAIL_ERROR_GRACE_MS`).

- **A Codex session couldn't say who it was (12 Dec 2026).** `quietdeck status` in a Codex TUI on a Mac answered "the
  deck doesn't know a session running in shell@nathans-mac", so the status board's check-in kept coming back. The node
  named a calling session in two ways: a headless turn it started, or a `CLAUDE_PID` that is an ancestor of the caller.
  Codex sets no `CLAUDE_PID`, and it runs every command from its app-server with `CODEX_THREAD_ID` set. So the TUI isn't
  an ancestor, and the pane variables in the app-server's environment can belong to any tab. Solved: the CLI sends
  `CODEX_THREAD_ID`. The node accepts it when its session list (from Fleetlayer) has that thread as a running Codex
  session and a process called `codex` is an ancestor of the caller. The tab and address come from the list, never
  from the caller. Still open: this proves the caller runs under Codex, not which of the app-server's threads it
  belongs to. Fleetlayer's sc-12618 does the same for its own CLI and MCP calls. A side lesson for test suites: a test
  that binds a socket, closes it and binds again can fail when another test spawns a process at that moment, because the child
  holds the listener's descriptor between its fork and exec. Tested: the node's tests, which cover the list match and
  the `codex` ancestor check (with a copy of `sh` named `codex`). Now: `crates/quietdeck-node/src/local.rs`
  (`verify_codex`, `has_ancestor_named`).

- **A new session's first message was a status nudge (12 Dec 2026).** The status board's check-in ("you have no row
  yet") reached brand-new Codex sessions seconds after they started. An empty session on agents-box-3 ran a turn
  before Nathan had typed anything, and a test session on the Mac had the nudge steered into its first turn. Cause:
  the first time the board saw an idle session, it took the session's start as its last work, so the session looked
  busy with no row. A session started with a prompt was working at once, which is busy too. Solved: the board notes
  when it first saw each session, and asks nothing until a full check-in window (30 minutes) has passed. The general
  lesson: a nudge about how a session is getting on needs the session to have got on first. Tested: the board's
  tests, where a working session gets nothing in its first window and one check-in after it. Now:
  `crates/quietdeck-server/src/board.rs` (`tick`), migration `0038_board_watch_first_seen.sql`.

- **Retire a fallback only after a week of logs says nobody used it (13 Dec 2026).** Two of Quietdeck's paths had a
  Fleetlayer equivalent: the deck's own handoff add/claim, and the node's own transcript search. From 5 Dec each
  fallback logged one info line per use. After the week, the deck had no handoff fallbacks (Loki, every pod), so on a
  deck set up with Fleetlayer, `quietdeck handoff add` and `claim` now answer 410 and point at
  `fleetlayer session handoff`. Solo keeps both. The transcript search fell back 25 times: twice on the agents VM
  during Ansible runs, and 23 times on the Mac, 22 of them in one five-minute stretch on 7 Dec when Fleetlayer's
  node stopped answering and searches queued. So it stays, and Fleetlayer's sc-12752 looks at the slow path. The
  general lesson: give a fallback a log line before you plan its removal, read every machine's log, and note which
  logs don't cover the whole window. Tested: the deck's handoff test (refused with Fleetlayer, taken without). Now:
  `crates/quietdeck-server/src/handoffs.rs` (`not_on_fleetlayer`), sc-8238.

- **A session with a status row was told it had none (14 Dec 2026).** factgraph codex set its row, and six minutes
  later got "you have no row yet". Its row was under its Codex thread, as it should be. The check-in was for a
  second, short-lived entry under the same tab: Fleetlayer had listed the thread's pane as its own session for a
  while, as on 13 Dec with `@w5:pBS`. The deck sends a check-in to `<tab>@<machine>`, so the message for the
  placeholder reached the thread. How it was found: the board showed the thread's row updated and its last check-in
  a day old, and the message's Fleetlayer client ID gave the time it was sent. Solved: an entry with no row gets no
  check-in while another running session in its tab has a row. The general lesson: when you address by a name that
  two records can share, check the other record before saying something about this one. Tested: the board's test
  with a thread and its pane placeholder in one tab, where only the thread and an unrelated session are asked.
  Still open: why Fleetlayer listed the entry twice (given to orca). Now: `crates/quietdeck-server/src/board.rs`
  (`tick`).

- **Retire a fallback once the slow path is fixed and a second week stays clean (21 Dec 2026).** The node's own
  transcript search stayed after the first week (above), because Fleetlayer's node ran one search at a time and missed
  Quietdeck's 20-second wait after a restart. Fleetlayer fixed that in sc-12752 (eaa33ea88). A second week of logging
  started once every node ran it (2026-12-13T03:07:21Z). On 21 Dec every node that ran that week had 0 fallback lines:
  nathan, triage, the overseer, talira and talira-worker on the agents VM, agents-box-2, agents-box-3 and the Mac.
  cigen-agents was paused all week, so the deck never asked it to search. The node now treats a refusal or a timeout
  from Fleetlayer's node as an error, and `who-has` lists that machine as searched by summary only. A machine with no
  Fleetlayer node, Quietdeck solo included, still searches its own transcripts. The general lesson: other users'
  journals on a shared VM need each user's own session to read them. homeserver pve (no root, not in the journal
  group) couldn't, and the overseer, triage and talira sessions each ran the grep on their own node. Tested: the
  node's tests for a missing Fleetlayer node (search here) and a refusal (error). Now:
  `crates/quietdeck-node/src/transcripts.rs` (`search_here`), docs/guides/with-fleetlayer.md, sc-8238.

- **On a Mac, "couldn't reach the deck" while curl gets through: Local Network privacy (23 Dec 2026).** After a kernel
  panic rebooted the Mac, every `quietdeck` command in a herdr pane failed with "couldn't reach the deck: error sending
  request for url (…)", while curl from the same pane got 200. macOS charges a pane's programs to the app it holds
  responsible for them. herdr's launcher had exited 40 ms after starting the server, so the Local Network grant could
  neither prompt nor apply, and every non-Apple program got EHOSTUNREACH on LAN addresses. Apple's /usr/bin curl, ssh
  and python3 are exempt, which hid it. Found by homeserver mac, comparing Homebrew and Apple binaries in the same pane.
  Solved in herdr (its server now disclaims responsibility for its panes; existing panes need a fresh herdr). Quietdeck's
  part: the CLI's connection errors now print every cause reqwest wraps, and on a Mac "no route to host" adds a pointer
  to the Local Network setting. Tested: the CLI's test of a wrapped error's causes. Now:
  `crates/quietdeck-cli/src/client.rs` (`sent`, `local_network_hint`).

- **A report's `<Default>` with an empty `cards=""` was accepted (26 Dec 2026).** Triage's script failed to add a card,
  carried on, and saved a report whose "Forward and archive" Default named no cards. The deck already refused a card ID
  that doesn't exist, but an empty list gave it no IDs to check, so Approve All had nothing behind that line. Lesson for
  agents that write reports from a script: stop when a step fails, and let the deck refuse what doesn't add up. Fixed:
  `report set` now refuses a Default whose `cards="…"` is empty (or only commas and spaces). Tested: the types crate's
  `defaults_name_their_cards`. Now: `crates/quietdeck-types/src/report.rs` (`default_cards`).

- **A jscpd upgrade fails the duplicate ratchet on code that hasn't changed (26 Dec 2026).** Dependabot's jscpd 5.4.3 →
  5.4.4 failed Lint with "11 new clones not in the baseline". Running both versions on the same tree and comparing
  their JSON reports showed nothing new had been copied: 5.4.4 finds 9 clones 5.4.3 missed, and measures 2 known ones a
  line shorter, which changes their fingerprints (it also writes baseline format 2). Fix: rebaseline with the new
  version in the same PR, after checking that every addition is old code. Tested: the full `scripts/lint`. Now:
  `.jscpd-baseline.json`, PR 131. Open: the 9 newly found clones are worth removing, one at a time (sc-13428).
  Follow-on (29 Dec): any checkout whose `web/node_modules` predated the upgrade still ran 5.4.3 against the new
  baseline and failed the same way. `scripts/lint` now runs the version `web/package.json` pins (through `pnpm dlx`)
  when the installed one differs. Tested by forcing a mismatch.

- **A health check that waits for the next attempt stays red after the cause is gone (30 Dec 2026).** pve's planned
  reboot took the overseer's node offline, and two wake-ups failed. The node was back 6 minutes later, but
  `/healthz/overseer` kept saying "wake-ups have failed since …" for hours, and Gatus alerted. The deck clears that error
  only when a wake-up gets through, and with the person asleep it had nothing to send: idle sessions and the periodic
  refresh wait until they're back. Nothing was lost (an untold session and a due refresh go again when they next count),
  so the only bug was the stale flag. Fixed: with nothing to send, the error clears once the overseer's session is
  running on a node connected to the deck. A pod restart wouldn't have helped: the error is kept in the database.
  Tested: `a_failed_wake_up_stops_failing_the_health_check_once_the_overseer_is_reachable`. Now:
  `crates/quietdeck-server/src/overseer.rs` (`clear_error_once_reachable`). Lesson: a check fed by "the last attempt
  failed" needs a way to clear when there's nothing to attempt.

- **An audit goes green when the vulnerable package leaves the lockfile (31 Dec 2026).** GHSA-2xrw-5p2q-h55j (js-yaml
  up to 4.3.2, high) failed `scripts/lint`'s audit on main, which blocked every push. In `clients/typescript`,
  `pnpm update --depth Infinity js-yaml` changed nothing: @redocly/openapi-core 1.34.24 (through openapi-typescript)
  pins js-yaml at exactly 4.3.2. Deleting js-yaml's entries from `pnpm-lock.yaml` and reinstalling made the audit pass,
  but only because js-yaml had dropped out of the lockfile; `grep js-yaml pnpm-lock.yaml` caught it before the commit.
  Fix: update the parent that pins it (`npm view <parent>@<version> dependencies.<pkg>` finds the pin, and the
  parent's later releases show which one moves). Redocly 1.34.25 pins 4.3.3. In `site/`, the parent asks for `^4.1.0`,
  so `npm audit fix` was enough. Lesson: after a lockfile fix, check the package is still there at the fixed version,
  and treat a lockfile diff with only deletions as a red flag. Tested: the full `scripts/lint` and the client's
  `pnpm run check` (generated schema unchanged). Now: PR 135; blog idea sc-13474.

- **Two checks that watch the same thing must hear each other (31 Dec 2026, sc-11802).** When a PR merged, the deck
  answered the Work entry waiting on it and the overseer took the entry off. Minutes later the due check told the
  overseer the same story was "due soon and not on Work": the story was still open on the board, and the runner's
  hourly list still had it. Fixed: an entry that clears itself marks its story's due task, and the due check leaves it
  alone for a day or until the runner's list drops it. A story still open after a day is named again. The deck's
  message to the writer now ends "and close sc-N if it's done". Tested: `a_task_whose_entry_cleared_itself_is_left_alone_for_a_day`
  and the waits tests. Now: `crates/quietdeck-server/src/due.rs` (`cleared`), `reports/waits.rs`, migration 0039.

- **A Dependabot PR's run has no secrets, so its visual check uploads nothing (2 Jan 2027).** GitHub gives runs that
  Dependabot starts only Dependabot secrets, never the repository's Actions secrets. CI's VisualCI step got an empty
  token, uploaded no screenshots and stayed green (it's `continue-on-error`). PR 141 moved Newsreader to 6.0.0, which
  changed all 36 screens, and its first run showed no VisualCI build at all. Merging it then would have put the changes
  on main unreviewed. Found because `list_builds` had nothing for the branch. Workaround: rebase the branch and push it
  yourself, so a run with the token uploads (build 365), then review. Now: `AGENTS.md` (VisualCI). Open: adding the
  upload token as a Dependabot secret would do it automatically, but dependency code in those runs could then read it.
