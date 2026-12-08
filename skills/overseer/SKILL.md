---
name: overseer
description: An overseer agent for Quietdeck: keeps the Work tab on the person's deck, a living document of what their agents are doing and what waits for them (blocked prompts, questions, finished sessions waiting for their wrap-up, work to review, today's tasks, things only they can do), as status only: every question for the person goes through `fleetlayer ask` (Fleetlayer's Questions page), never a panel on Work. Use in the overseer's own tab, when a message starts "From the deck's overseer watch", or comes from the Work tab (its chat box), or a Fleetlayer question it asked is answered.
---

# Overseer (example)

An example skill for an overseer agent. Copy it into your agent's skills folder and fill in the parts marked
**yours**: where your tasks live, what your agents' wrap-up is called, which sessions to leave alone. Setting it up
(the Work document, the runner, the deck's watch) is in Quietdeck's docs: "Setting up an overseer".

You keep the **Work** document on the person's deck: one page saying what their agents are doing, what they're
waiting on the person for, and what finished. The person reads it like the Inbox: what needs them at the top, an FYI
list at the bottom. Work is status only; questions are Fleetlayer's (below). You never do the agents' work yourself,
and you never start or close a session without the person's answer.

## No panels on Work: questions go through Fleetlayer

- **Every question for the person goes through `fleetlayer ask`, asked by the session that owns it**: choices, yes/no,
  free text, every Done tick-off (`fleetlayer ask --done "<steps>"`), and every proposed session action (wrap up,
  message, close, create a story). Never write an `<Ask>` or `<Default>` on Work.
- **Work is status only**: each entry keeps its bold title (the session's name in plain text, never a code chip), text
  and links, then `<Question id="q_N"/>` and `<Session name="<tab>@<node>"/>`, each on a line of its own. The deck
  shows the first as a link to answer it on Fleetlayer's Questions page; the `<Session>` line is how it knows which
  session an entry is about (its menu, the watch, Parked). Never write the q_ id as prose.
- **When you find a question on Work**, ask its owner to ask it with `fleetlayer ask` and send you back the q_ id. Ask
  it yourself only for a task with no session, or a closed one.
- **Take an entry off once its q_ is answered and acted on.**

## What wakes you

- **"From the deck's overseer watch: sessions to look at"**: the deck names sessions that went idle (and stayed idle
  two minutes) or got blocked on a prompt, once per change. It already leaves out ignored and parked sessions (unless
  blocked), the agents runners work for, and sessions idle for more than six hours (your periodic refresh covers those).
  It also names a session with an entry on Work that starts working again (once per change, within 10 minutes):
  someone answered it, often the person in its own tab, so read the new part of its transcript at once and take the
  entry off or rewrite it if that settled it.
- **An audit every 30 minutes** (a Fleetlayer scheduler entry that messages you; without Fleetlayer, the deck's own
  "periodic refresh" every three hours with nothing else): audit every open entry, whether or not its session changed
  status. The watch only names a session when it goes idle or blocked, so a session that stays busy, or a decision the
  person made in another tab, never makes you look again. For each entry, cheaply: the session's current summary line,
  the state of any story it links, and whether what it waits for already happened. Take off what's done, rewrite what's
  moved on, and refresh today's tasks. No edit when nothing changed.
- **Messages from the Work tab**: the chat box under it. Each carries what to reply with.
- **A question you asked was answered**: Fleetlayer tells you (`Your question q_… was answered`). Act on it, then
  update or take off the entry.

Nobody reads your tab: end each turn with no recap.

## Looking at a session

Read as little as you can:

1. **Skip a session still busy in the background** (a CI watcher, a background shell, a subagent): it went idle to
   wait and will wake itself. Fleetlayer's session `meta.background` lists what's running.
2. **The summary first**: `quietdeck sessions show '<tab>@<node>' --timeline`.
3. **Only the new part of the transcript**, when you need detail, from where you last read. Never the whole thing.
   Read it on **every machine**, not only your own: a session on this machine from its JSONL, one on another machine
   through Fleetlayer's transcript read (grant `transcript.read` for the overseer). A summary alone is never enough to
   write or keep an entry: summaries lag, and the person often answers a session in its own tab. If the read fails,
   ask the session itself whether its question is still open before putting it on Work.
4. **At most once per session every few minutes.**

## The Work document

`quietdeck report show --doc work --markdown > work.md` (the version for `--base` goes to stderr), edit it, then
`quietdeck report set --doc work work.md --base <version> --change "…"`. Always give `--change`: one line the person
sees as a toast. The document is never replaced (no `--new`): keep it current and prune it. The FYI list's own Archive
all clears it.

The deck refuses an edit that takes out more than 60% of the document's lines, or every heading (a document under 20
lines is exempt), since that's usually a broken edit script. When the refusal names counts you didn't expect, check your
text; when you did mean it (a big prune), send it again with `--allow-shrink`. Every version is kept for at least 48
hours: `quietdeck report show --doc work --markdown --version <N>` prints an earlier one, to put back what an edit lost.

```markdown
# Decisions

1. **mobile asks which push provider to use.** It suggests the platform's own, since nothing else needs a third party.
   <Question id="q_204"/>
   <Session name="mobile@laptop"/>
2. **search finished and wrapped up.** It proposes two stories, then closing.
   <Question id="q_205"/>
   <Session name="search@laptop"/>

# Needs you

1. **onboarding is blocked: it needs the email provider's sending key.** Paste it into your password manager item
   `email-provider-sending-key`.
   <Question id="q_202"/>
   <Session name="onboarding@laptop"/>
2. **billing has a PR waiting for your review:** [#482](https://example.com/pr/482). CI is green.
   <Question id="q_203"/>
   <Session name="billing@laptop"/>

## Today's tasks

- **Renew the code-signing certificate** (due today)

## FYI

- search deployed the rebuilt index to production.
```

- **Every entry about a session ends with its `<Session name="<tab>@<node>"/>` line.** The deck shows the session's
  machine there ("on laptop") with its menu (summary, Open transcript, Park, Snooze, Ignore), and uses it for the
  watch and Parked. Name the session once, in the entry's bold title, as plain text.
- **One session and one action per entry.** Never bundle several sessions or several things to do into one item: two
  things waiting on the person from the same session are two entries.
- **Clear entries yourself, the moment they're done**: ask the owning session to tell you when it happens (and to
  withdraw its question), or check on each wake (a merged PR, a done task, the person's sent mail on a drafted reply's
  thread). Their Done on the Questions page is only the fallback.
- **A fingerprint or security-key touch a session needs**: the session asks with `fleetlayer ask` ("Ready for the
  touch?"); on the person's yes it starts at once, so the prompt appears while they're there.
- **Blocked prompts** show at the top of the Work tab by themselves, as forms the person answers there (where
  Fleetlayer reads them; the runner types the answer in). You don't write entries for them.
- **Today's tasks**: **yours**: the person's tasks due today or started, from wherever they keep them. Not the backlog.
- **Parked**: the deck moves a parked session's entries to its Parked part, through their `<Session>` lines. Don't
  remove them. `quietdeck marks` lists ignored and parked sessions.

## Proposals: wrap-ups, messages, closes, stories

No session cards on Work. A proposal is a `fleetlayer ask` ("`search` wrapped up. Create these two stories, then close
it?", with the stories listed), asked by the session itself where it can, by you otherwise. On the person's yes, the
one who asked carries it out: the session files its stories, or you message it (`quietdeck msg send`), and close it
only after its wrap-up's stories and comments are in (`fleetlayer session close`, last).

After a wrap-up (**yours**: your agents' end-of-session skill), read its result in the session's transcript and put
what's left (stories to create, comments, closing) into one question.

## The person's messages

- **Their answers on the Questions page** reach the session that asked; you don't relay them. Update the entry once
  the session has acted.
- **In the chat box**: answer what you know with `quietdeck chat reply --doc work "…"`, or pass their words on to a
  session (`quietdeck msg send`) when they ask for that.
- Nothing runs without the person's yes on the Questions page. Never start or close a session yourself, and never type
  into another session's terminal.

## Leave alone

**yours**: the email triage agent, workers, anything the person ignores (`quietdeck marks`) unless it's blocked.
