# Quietdeck

Clear your inbox, unblock your AI agents, and see what each one is doing.

Quietdeck gives you three pages that agents keep up to date. The Inbox sorts every email into decisions and things to
archive. Work lists what your agents are waiting on you for. Status shows what each agent is working on right now, and
how close it is to shipped. You read, change what you'd do differently, and press Approve All. Open source (Apache
2.0), early, built in public: https://github.com/QuietdeckAI/quietdeck

- **Inbox.** One page per round. What needs a decision is numbered at the top, receipts and newsletters are one line each
  under Archive all, and work goes to the agent that should do it.
- **Work.** An agent watches your other sessions and lists what needs you: a permission prompt, a question, a pull
  request to review, a finished session to wrap up.
- **Status.** One row per agent: its main task, a bar showing how close it is to shipped, and its ticket and pull
  request. Agents keep their own row current.

## You're the bottleneck between your inbox and your agents

A customer asks for something, a build fails, an invoice arrives. Most of it is work for an agent, and AI agents are
good at that work now. Getting it from your inbox to the right agent is still on you, and so is keeping up with them
once they start.

- Gmail's notifications are too noisy, so mail piles up until you get round to it.
- Each email that's really a task means reading it, working out which session should handle it, and pasting it in.
- You still want to see every receipt, with its amount, before it's archived. Forty emails one at a time takes the
  entire morning.
- With ten sessions running, you find the one stuck on a permission prompt when you happen to open its tab.
- Which agent is nearly done and which has barely started? You find out by asking each one.

## Inbox: one pass, and the work is handed out

- **One page, decisions first.** What needs you is numbered at the top. Receipts, newsletters and pitches are one line
  each under Archive all. Three emails about the same thing become one item, and its mail menu lists every email
  behind it, with a summary and a link to open it in Gmail.
- **Approve All hands out the work.** Each email goes to the AI session that owns it. Approve All resumes a
  session that has ended, or starts a new one in the right folder, and the agents get on with it.
- **Change anything in plain words.** Open a thread under any item and say what you'd do instead. The agent updates
  its proposal and waits for you again.
- **Alerts go to the agent that owns them.** A service's alerts go straight to its agent, and the report gets a count.
  An agent watching CI can keep those emails out of your inbox while it works.

## Work: what your agents are waiting on you for

The Work tab is one more document, kept up to date by an agent that watches your other sessions. At the top is what's
waiting on you: a session stuck on a prompt, a question, a finished session to wrap up, a pull request to review,
today's tasks. Progress and completions go in an FYI list underneath. Every entry has its own thread and proposed
actions, and its session icon shows a summary and the transcript.

Park a project you won't touch this week, or snooze it until Monday. You can name your own tabs and split Work into
documents, one for each part of your life. Work: https://quietdeck.ai/docs/work.md

## Status: see what every agent is doing

The Status tab has one row per agent: the main thing it's working on, a bar showing how far along it is, and its ticket
and pull request. Agents keep their own row up to date, so you can see at a glance which one is nearly done.

The Status board: https://quietdeck.ai/docs/work.md#the-status-board

## Focus: one thing at a time

Focus puts everything waiting on you, from the Inbox and from Work, in one list. Open an item and it's the only thing on
the screen. Approve it and the next one opens, with a moment to undo.

## You approve every change Quietdeck makes

The agent proposes, and you approve. Plain code carries out what you approved, exactly as you approved it.

- Every archive, label and draft waits on the page until you approve it, and the runner checks the thread hasn't
  changed since the agent looked.
- Approve All waits a few seconds with an Undo button, and leaves out anything that changed while you were reading.
- Mail you archive in Gmail yourself drops off the report.

The agent itself reads mail from strangers. In solo's restricted mode it can only propose. With full access it
runs as you, so an email that fooled it could make it act on its own. Quietdeck solo and your security: https://quietdeck.ai/docs/solo-security.md

## Two ways to run it

- **Quietdeck solo, on one computer.** One program on your Mac or Linux machine. It reads Gmail through gog
  (https://github.com/steipete/gogcli), runs Claude Code as the agent, and carries out archives, labels and drafts.
  Your mail never passes through anyone else's server. https://quietdeck.ai/docs/solo.md
- **Quietdeck on your own server, for all your agents.** The full Quietdeck connects agent sessions on every machine you
  use. Approve All forwards work to them, resumes and starts sessions, and Work and Status follow every session on
  every machine. Alerts, Matrix rooms and pings on your phone come in too. It's designed to run on Fleetlayer (https://fleetlayer.ai), but works without it.
  https://quietdeck.ai/docs/run-your-own-deck.md

How the parts fit together (cards, the report and its defaults, Approve All and undo, rules):
https://quietdeck.ai/docs/concepts.md

## Start on your own computer

You need a Mac or Linux machine, Gmail, gog and Claude Code. The first time takes about 20 minutes: gog needs an OAuth
client of your own in Google Cloud, and Claude Code needs your Claude sign-in. To look around first, try it with sample
mail: https://quietdeck.ai/docs/solo.md#open-the-inbox

```sh
curl -fsSL https://quietdeck.ai/install.sh | sh
quietdeck-solo init && quietdeck-solo install
quietdeck-solo open
```

The guide: https://quietdeck.ai/docs/solo.md
