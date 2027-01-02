# Quietdeck

Quietdeck is open source under the Apache License 2.0 (`LICENSE`, since 30 November 2026; it was FSL-1.1-ALv2
before). Keep `NOTICE` up to date when you adapt code from another project.

## Design

Before you design or change anything a person sees (the deck, the phone app, quietdeck.ai, the docs, CLI output), read
`DESIGN.md`: the words, tokens, components, limits and the checklist a visible change goes through. It wins over
anything general in a design skill. A visible change says in its commit what it removed and its counts (steps, words),
and gets a design review from someone other than its builder.

## Code from other projects

- **Apache 2.0 and MIT projects** (herdr, herdr-core, herdr-app): code can be borrowed. Keep their copyright notices
  and NOTICE file, and mark files you change.
- **GPL and AGPL projects** never go into Quietdeck, not even a snippet. `herdr-mobile-relay` (`~/code/herdr-mobile-relay`)
  is AGPL-3.0. Quietdeck's relay is our own design, not a port: when writing Quietdeck code, don't read anything under
  `~/code/herdr-mobile-relay`.
- Check a project's licence before taking anything from it, and ask Nathan about any other copyleft licence.

## Builds and tests run on docspring-dev

`mise run ci` (`scripts/ci`) runs what CI runs, in one command: lint, rust, client, web, site and mobile, or
`scripts/ci <job>` for some. CI's jobs call the same script. Without cargo here, its Rust parts go through
`scripts/on-dev` (without the coverage floor) and the browser tests are left to CI.

Rust builds, tests and clippy run on docspring-dev, the home server, never on a Mac: the workspace's `target/` grew
past 50 GB on Nathan's Mac and filled its disk. Use `scripts/on-dev test`, `scripts/on-dev clippy`,
`scripts/on-dev check` and `scripts/on-dev build` (cargo arguments go after the command). `test` copies back the
TypeScript that ts-rs writes to `web/src/types`. Give each checkout a `.dev-host` (gitignored) that starts `pool build`
and lists the build boxes, as fleetlayer's does without its `laptop-build` line, so on-dev builds on whichever box of
Fleetlayer's build pool is free; pinning one box (`QUIETDECK_DEV_HOST`) makes a build wait while others sit idle. The web app (pnpm, Vite, Playwright) runs locally. The one Rust build
on a Mac is the dev deck's server, whose data stays there: `scripts/dev-deck-build` builds only that, without debug
info, in `~/.cache/quietdeck-dev-deck`.

Release images build on docspring-dev too: `scripts/build-images --wait <commit>` pushes
`harbor.home.ndbroadbent.com/quietdeck/deck:<sha>` and `node-bin:<sha>`, which the homeserver session deploys.
A Mac has no release binary: its node is built on the Mac itself with `scripts/install-node-from-source <commit>`
(release build only, in `~/.cache/quietdeck-node-build`, a temporary worktree), the one other Rust build allowed there.

## Formatting

A pre-commit hook formats what you commit; CI doesn't check formatting (Nathan, 5 December 2026). Run
`lefthook install` once per clone. `lefthook.yml` runs `scripts/fmt-rust` on staged Rust files (the pinned toolchain's
rustfmt, here or, on a machine with no Rust toolchain, on docspring-dev through a tar over ssh: nothing is built) and
`scripts/fmt-web` on staged files under `web/` and `clients/` (oxfmt, pinned in `web/package.json`, configured in
`.oxfmtrc.json`, which leaves the generated `web/src/types` and `clients/typescript/src/schema.ts` alone). Both rewrite
the files and add the changes to the commit. A file rustfmt can't parse stops the commit with its error.

The same hook fixes spelling (typos), scans the staged changes for secrets (Betterleaks) and lints changed workflows
(actionlint); the pre-push hook and CI's Lint workflow run `scripts/lint`: actionlint, zizmor, typos, and Betterleaks
over the whole history, oxlint on the TypeScript of `web/`, `clients/` and `site/` (`.oxlintrc.json`; warnings
fail, pinned in `web/package.json`), no native `<select>` in any UI (`scripts/lint select`), every lint suppression in the code gives its reason and is
rationed per file in `.lint-suppressions` (`scripts/check-suppressions`; Rust's `#[allow]` says it in `reason = "…"`), no source file grows past
800 lines (`scripts/check-file-length`; the longer ones in `.file-lengths` may only shrink, and
lower their line there when they do), no new duplicated block of 10 lines or more
(jscpd, `.jscpd.json`; today's are fingerprinted in `.jscpd-baseline.json`, and one removed leaves it too), no unused file, export or dependency (Knip in `web/`, `clients/typescript` and `site/`, each
with its `knip.jsonc`; cargo-shear on the crates, where there's cargo), ShellCheck on every shell script (`.shellcheckrc`), every link in the Markdown with lychee (`lychee.toml`: links within the repo, anchors included, on each push; web links too on the daily run), the deck's migrations numbered in order with no gap or reused number, and none already on main renamed or edited (`scripts/check-migrations`; sqlx won't start a deck whose applied migration changed: put a change in a new one), and none the branch adds dropping or renaming without `[allow-destructive-migration]` and the reason in one of the branch's commit messages, never only the pull request's body, which a squash merge leaves out (main's deploy runs the same check, but after the merge, when splitting the migration is no longer allowed), what ships checked before it does (`scripts/check-package-contents`: the client's `npm pack` holds exactly its tracked `src/`, `LICENSE`, `README.md` and `package.json`; every crate says `publish = false`, since they embed files from outside their folders; and each release archive holds just the three binaries, `LICENSE`, `NOTICE` and `README.md`), the phone app's Gradle test tasks run as many tests as their source sets hold (`apps/mobile/scripts/check-test-count`: Gradle passes a task that ran none), CI's tests run under cargo-llvm-cov and fail below a
line-coverage floor (75%, in `ci.yml`; raise it as coverage rises, never lower it), and CI's (also daily) adds cargo-deny (`deny.toml`: vulnerabilities, licences, sources; an
ignore that no longer matches fails, and each says when to look again), pnpm and npm audit, and hadolint on the
Dockerfiles (`.hadolint.yaml`). CI's image job scans the built deck with Trivy (fixable high and critical
vulnerabilities, forbidden licences; exceptions in `.trivyignore.yaml`, each with a reason and an `expired_at` at most
six months out). Base images are pinned by digest as well as tag. Dependabot proposes
updates weekly, grouped per ecosystem, once a release is 7 days old (`.github/dependabot.yml`); Rust, Node and TypeScript's major versions move by hand,
everywhere at once. One exception: clients/typescript type-checks with TypeScript 7 (`typescript-7`, an alias) but keeps `typescript` 5 for openapi-typescript, whose generator needs TypeScript 5's compiler API (`ts.factory`), which 7's native compiler doesn't have. Pin anything by hand only at a version 7 days old, or Dependabot's cooldown can't resolve it. The
tools' versions are pinned in `mise.toml` (`mise install` once). An exception goes in its
tool's file with the reason: `_typos.toml`, `.github/zizmor.yml`, and for Betterleaks `.betterleaks.toml` (a value that
recurs, allowed by value) or `.betterleaksignore` (a one-off finding in history, by fingerprint). Every action is pinned to a
commit SHA (`pinact run` rewrites a new `uses:`), and every checkout sets `persist-credentials: false`.

## Dropdowns: never a native `<select>`

Nathan, 8 December 2026, for all his products: "i want to ban default html select controls". The browser's own
dropdown is shorter than the inputs and buttons beside it, with its chevron jammed against the edge. Pick a value with
`Select` from `web/src/components/ui/select.tsx` (Radix Select): its trigger is the height of an `Input` or `Button`
of the same size (`size="sm"` or the default `md`), with the chevron inset and a styled list that works with the
keyboard and in dark mode. An option may have the value `""` (a "Choose…" or "any" choice): `Select` maps it for Radix.
In Playwright, open it with `getByRole("combobox", { name })` and pick with `getByRole("option", { name })`;
`selectOption` works only on a native one. `scripts/lint select` fails on a bare `<select>` in `web/`, `clients/` or
`site/`. A menu of actions, not a value, is `DropdownMenu`.

## Adding an API route

The deck's API is published as an OpenAPI spec (`api/openapi.json`, served at `/api/v1/openapi.json`), generated
from the handlers by aide, so every route must be visible to it:

- Add it in `api.rs` (or `passkeys.rs`) with `.api_route("/path", post(handler))`, without the `/api` prefix (it's
  mounted at `/api/v1` and `/api`). A plain `.route` is invisible to the spec, and a test fails on one.
- Give it a line in `OPERATIONS` in `crates/quietdeck-server/src/openapi.rs`: operationId (the handler's name), tag,
  one-line summary; `ui("report", …)` for what only the default web app uses. A test fails until it has one.
- Path parameters are named structs: `Path(Id { id }): Path<Id>` (also `TextId`, `NodeName`). A bare `Path<i64>`
  drops the parameter from the spec. Query structs and body types derive `JsonSchema`.
- Within v1, change the API only additively (`api/README.md`); raise `API_VERSION`'s minor version when you add.
- Older nodes and CLIs stay in the field for days, and some types they read refuse unknown fields
  (`#[serde(deny_unknown_fields)]`: `SenderAuth`, `CardInput`, actions). A new field the deck sends back on one of
  them breaks every older CLI at once. On 28 November 2026 `sender_auth.spf_pass` stopped triage posting cards until
  its node was updated. Make such a field `Option` with `skip_serializing_if = "Option::is_none"`, and roll out a
  node-bin before anything sets it.
- Run `scripts/on-dev test`, which rewrites `api/openapi.json`, and commit it: CI fails when it differs from the code.
  Then `pnpm install && pnpm generate` in `clients/typescript` and commit `src/schema.ts` (and `API_VERSION` in
  `src/index.ts` when the spec's version moved): CI checks that too.

## VisualCI

VisualCI checks the deck's main screens on every push: `web/e2e/screens.spec.ts` (Inbox, Work, Status, Sessions,
History and Rules, light and dark, desktop and phone) in CI's `web` job, uploaded as `visualci.yml` says. The spec answers the API itself
from a made-up fleet at a fixed time (`web/e2e/screens.fixtures.ts`), so only a change to the app changes a picture.
A change never fails CI: the commit's VisualCI check waits (once the VisualCI GitHub App is installed on the repo; until then, read the build over MCP). After a push that touches `web/`, read the build over
the VisualCI MCP server (`get_build`, then `get_snapshot` with `crop: changed` for each change), approve the changes
you meant with `review`, and fix the code and push again when a change wasn't meant. Keep the fixtures' data and clock
fixed, and never commit screenshots. A run Dependabot starts gets no Actions secrets, so its VisualCI step uploads
nothing and the PR looks green with no build (#141's font update changed all 36 screens, 2 Jan 2027). Before merging
a Dependabot PR that touches `web/` or its packages, rebase it and push it yourself, then review that run's build.
Run the shots locally with `pnpm build && pnpm exec vite preview --port 4400`, then
`QUIETDECK_E2E_BASE_URL=http://localhost:4400 pnpm exec playwright test e2e/screens.spec.ts`. Set up an agent with
`claude plugin marketplace add DocSpring/visualci && claude plugin install visualci@visualci` (`/mcp` signs in once).

## Watching CI

Pushing main deploys the deck, and CI takes about 15 minutes. After a deploy, `scripts/smoke <deck URL> [<commit>]`
checks the deck from outside: it serves that commit (`/.well-known/quietdeck` names it), and its app, an asset, the
API spec and the API's sign-in check answer. Don't watch it: after a push, run
`fleetlayer subscribe ci --commit` in your checkout and stop. Each workflow's result for your commit arrives as a
message, and the subscription ends by itself. Only if it says nothing arrived, check once with `gh run view <id>`.
Never run `gh run watch`, `gh pr checks --watch` or a loop over `gh run list`: every agent on Nathan's account shares
one GitHub API limit (5,000 calls an hour), and polling used it up on 27 November and 4 December 2026, failing every
session's `gh` until the hour turned. When `gh` answers 403, `gh api rate_limit` says when it resets. A weekly Flakes run
(`scripts/flake-digest`) lists the jobs that failed and passed on a rerun of the same commit, or only on the Mobile
workflow's own Gradle retry, and goes red when one flaked in more than 2 runs that week: fix the flake, don't just
rerun. Several sessions push to main, so a newer push can cancel your run: the newest run that contains your commit is the one that counts.

## Guides to write

Every time you run into something others will hit too, document it for the people who follow in our footsteps: a
setup step, a footgun (a prompt that blocks unattended sessions, a config that silently does nothing), a safety rule, a
design reason. This is a rule, not a nicety (Nathan, 25 November 2026).

1. Add an entry to `docs/guides-to-write.md` in the same change, saying what it is, how it was solved, how it was
   tested, what's still open and where the knowledge lives now (a file, a commit, a runbook).
2. Send it to the planning session (`quietdeck msg send --to "planning@nathans-mac"`): the problem, the fix, how it
   was tested, and what's still open. Planning gathers it for Quietdeck's docs and for MailExec's, whose users run
   agents on their own machines too.

Do it when the problem is solved, not later: fast sessions move on, and nothing may fall through the cracks before the
guides are written.
