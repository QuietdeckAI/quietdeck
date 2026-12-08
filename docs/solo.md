# Getting started

Quietdeck solo runs on your own computer and helps with your email: an AI agent reads what arrives, writes a short
report of what needs you, drafts replies and proposes what to archive. You read the report in your browser, change
what you'd do differently and approve. Solo changes nothing in your mail until you do (with full access, an agent
fooled by an email could; see below).

It's one program, `quietdeck-solo`, running in the background on a Mac or a Linux machine. It needs no server, no
public address and no account with anyone: your mail stays between your computer and Google.

## How it works

- **The runner** watches your Gmail with [gog](https://github.com/openclaw/gogcli), a command-line tool you sign in to
  once. When mail arrives, it tells the agent which emails are new. It's also what carries out what you approve:
  archiving, marking read, labelling and saving drafts.
- **The agent** is your [Claude Code](https://docs.anthropic.com/en/docs/claude-code), run once for each batch of new
  mail. It reads each email in full with gog, researches with your files, notes and the web, and posts its proposals
  (cards) and the report through the `quietdeck` command. By default it has full access to your computer, like your
  own Claude Code; you can restrict it instead.
- **The Inbox** is a web page on your computer, at `http://127.0.0.1:7350`. It shows the agent's report, with what it
  proposes for each email. You approve one item, change it, or approve everything at once.

Solo itself never sends mail. What you approve is carried out by the runner, which can archive, mark read, label and
save drafts and nothing else, so a reply the agent proposes is saved as a Gmail draft for you to read, change and send
yourself. The agent is told never to change your mail itself, but nothing enforces that: with full access it runs as
you, with your gog sign-in, so an email that fooled it could get it to send mail. In restricted mode it can't. **The
agent reads mail from strangers with full access to your computer, so read [Quietdeck solo and your
security](solo-security.md) before you start**: it explains the risk and the restricted mode.

## What you need

- **A Mac or a Linux computer** that's on while you want mail triaged. Solo runs as a background service that starts
  when you log in.
- **Gmail.** Solo reads Gmail through gog. Other mail services aren't supported yet.
- **gog**, a command-line tool for Gmail, signed in to each Gmail account. Its sign-in needs an OAuth client of your
  own in Google Cloud, which takes about 20 minutes to set up the first time: see [Sign gog in to your
  mail](#sign-gog-in-to-your-mail).
- **Claude Code**, installed and signed in (a Claude subscription or an API key). The agent runs as `claude -p`.

## Install

```sh
curl -fsSL https://quietdeck.ai/install.sh | sh
```

It downloads the release for your machine (macOS or Linux, Apple silicon, Intel or ARM), checks it against the
release's checksums and puts `quietdeck-solo`, `quietdeck` and `quietdeck-node` in `~/.local/bin`. Run it again to
update. Solo doesn't need `quietdeck-node`: it runs agents on each machine of the full Quietdeck, and solo has it built in.

### From source

With a Rust toolchain ([rustup](https://rustup.rs)) and Node.js 26 with pnpm, build the web app first, so the Inbox is
built into the program, then install `quietdeck-solo`:

```sh
git clone https://github.com/QuietdeckAI/quietdeck
cd quietdeck
pnpm -C web install && pnpm -C web build
cargo install --locked --path crates/quietdeck-solo
```

`cargo install` puts `quietdeck-solo` in `~/.cargo/bin`. If you skip the web build, solo still runs, but the Inbox
page only says "This build has no web app".

## Sign gog in to your mail

gog reads your Gmail through an OAuth client: a small app of your own in Google Cloud, which Google asks you to allow
once. Setting it up takes about 20 minutes the first time, and you do it once for all your Gmail accounts.

Install gog first: `brew install openclaw/tap/gogcli`, or see gog's [install
guide](https://github.com/openclaw/gogcli/blob/main/docs/install.md) for other ways. Then:

1. Create a Google Cloud project at [console.cloud.google.com/projectcreate](https://console.cloud.google.com/projectcreate).
   Any name will do.
2. Turn on the [Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com) for it: **Enable**.
3. Set up the [OAuth consent screen](https://console.cloud.google.com/auth/branding): an app name, your email address,
   and **External** for its audience.
4. On its [Audience](https://console.cloud.google.com/auth/audience) page, click **Publish app**, then **Confirm**.
   While the app is in testing, Google signs gog out every seven days. Publishing doesn't send it to Google for review.
5. Create the OAuth client on the [Clients](https://console.cloud.google.com/auth/clients) page: **Create client**,
   application type **Desktop app**. Click **Download JSON** in the dialog that follows, before you close it: the
   secret isn't shown again.
6. Give the file to gog:

   ```sh
   gog auth credentials set ~/Downloads/client_secret_*.json
   ```

7. Sign gog in to each Gmail account you want triaged, with access to Gmail:

   ```sh
   gog auth add you@gmail.com --services gmail
   ```

   A browser opens. Google warns that it hasn't verified the app, since it's your own: click **Advanced**, then the
   link to go to your app, and allow access. On a computer with no browser, add `--manual`.

Check it can read your mail: `gog --account you@gmail.com gmail search 'in:inbox' --max 3`.

## Set it up

```sh
quietdeck-solo init
```

`init` finds the accounts gog is signed in to and writes two files:

- `~/.config/quietdeck/solo.yaml`: your settings (the accounts, the Inbox's port, the agent).
- `~/.config/quietdeck/solo-agent.md`: the agent's instructions. Read them: they're plain English, and you can change
  them.

To choose the accounts and what the Inbox calls them, name them yourself:

```sh
quietdeck-solo init --account personal=you@gmail.com --account work=you@example.com
```

`--model sonnet` picks the Claude model the agent uses, `--port` the Inbox's port. Running `init` again needs
`--force`, and replaces both files.

## Start it

```sh
quietdeck-solo install
```

This runs solo as a background service that starts when you log in: a launchd agent on a Mac, a systemd user service
on Linux. On Linux, run `loginctl enable-linger "$USER"` once if it should keep running while you're logged out.

To try it in a terminal first instead, run `quietdeck-solo run` and stop it with Ctrl-C.

## Open the Inbox

```sh
quietdeck-solo open
```

This opens the Inbox in your browser, signed in. The link it uses works once, for five minutes; your browser then stays
signed in. Run `quietdeck-solo open --print` to get the link without opening a browser.

On its first run, solo hands the agent the newest mail in your inbox (up to 25 messages), so the first report has
something in it within a minute or two. After that, new mail is triaged as it arrives.

Until the first report arrives, the empty Inbox offers **Try it with sample mail**: made-up emails to approve, which send
nothing. **Clear samples** takes them away, and so does the first real report.

Sample mail needs neither gog nor Claude Code. To look around before you set them up, run
`quietdeck-solo init --account personal=you@gmail.com`, then `quietdeck-solo run`, and `quietdeck-solo open` in another
terminal.

## Using it

The report starts with what needs you, numbered, then the routine mail grouped under headings, ending with one
**Archive all** for everything that only needs archiving. Each item says what the agent proposes.

- **Approve** an item to carry it out, or **Approve All** for everything on the report.
- **Change this** on an item to say what you'd do instead, in your own words ("keep this one, I'll reply myself",
  "label it Receipts"). The agent updates its proposal; nothing runs until you approve the new version.
- **Drafts** the agent wrote are in Gmail's Drafts folder once you approve them, and on the Inbox's Drafts tab. Edit and
  send them from Gmail.
- **The chat box** under the report talks to the agent, for anything else.

Archiving in Gmail yourself is fine: solo notices within a few minutes and takes those emails off the report.

## Keep an eye on it

When something stops working (gog's sign-in expired, Claude Code can't start), the Inbox shows a warning in the top
right until it's fixed, saying what's wrong. From a terminal:

```sh
quietdeck-solo status
```

prints the same, and exits with 1 when something is wrong, so a health checker can run it. The logs are in
`~/Library/Logs/quietdeck-solo.log` on a Mac, and `journalctl --user -u quietdeck-solo` on Linux.

## Change the settings

Edit `~/.config/quietdeck/solo.yaml` or the agent's instructions, then restart solo with `quietdeck-solo install`.
[solo.yaml and the quietdeck-solo command](solo-reference.md) lists every setting.

## Stop it

`quietdeck-solo uninstall` stops the service and removes it. Your settings, the reports and solo's record of your
mailbox stay in `~/.config/quietdeck` and `~/.local/share/quietdeck/solo`; delete those folders to start from scratch.

## When something goes wrong

| What you see | What to do |
|---|---|
| "gog isn't signed in to … any more" | Sign in again: `gog auth add <address> --services gmail`. If it happens every week, the app is still in testing: publish it ([step 4](#sign-gog-in-to-your-mail)), then sign in again with `--force-consent` added. |
| "gog isn't installed or isn't on PATH" | Install gog, or set `gog: { bin: /full/path/to/gog }` in solo.yaml. Then `quietdeck-solo install` again, which also records your current PATH. |
| "The agent's last turn failed" | Check Claude Code works in a terminal (`claude -p "hello"`). The error after the colon says what failed. |
| The page says "sign in on this machine" | Run `quietdeck-solo open` again: each link works once. |
| "This build has no web app" | Build the web app (`pnpm -C web build`) and install solo again. |
| `quietdeck-solo status` says it isn't answering | Solo isn't running: `quietdeck-solo install`, then check the log. |

## What solo doesn't do yet

Solo is the smallest Quietdeck: one computer, Gmail, one agent, and the Inbox's mail actions. It doesn't send mail
(a reply stays a draft you send yourself) or forward it to other agents, start other agent sessions, or create tickets or calendar events. Its agent is Claude
Code: Codex can't be limited the same way yet ([why](solo-security.md#why-the-agent-is-claude-code-not-codex)). The full
Quietdeck, with a deck on a server and agents on several machines, is in
[Run your own deck](run-your-own-deck.md).
