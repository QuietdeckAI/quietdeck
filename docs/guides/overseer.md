# Set up an overseer

When ten agent sessions run at once, the hard part is knowing which ones are waiting on you. One is stopped on a
permission prompt, one finished an hour ago and wants wrapping up, and one asked you a question before lunch. The
**overseer** is an agent that watches them for you and keeps the [Work](../work.md) tab: what needs you at the top,
progress and completions underneath, and the session each entry is about.

This guide assumes a full deck with a runner and a triage agent already working ([Run your own deck](../run-your-own-deck.md)),
and sessions that run through [Fleetlayer](with-fleetlayer.md). Fleetlayer tells the deck when a
session goes idle or stops on a prompt.

## 1. Where it runs

The overseer reads your sessions' summaries and transcripts, not strangers' mail, so it can run as your own user, next to
the sessions it watches. Give it its own folder for notes:

```sh
mkdir -p ~/agents/overseer
```

## 2. Its instructions

The overseer's instructions are a skill. Start from the
[example skill](https://github.com/QuietdeckAI/quietdeck/blob/main/skills/overseer/SKILL.md): copy
`skills/overseer` into your agent's skills folder (`~/.claude/skills/overseer` for Claude Code) and fill in the parts
marked **yours**: where your tasks live, what your agents' wrap-up is called, which sessions to leave alone. It
already covers what wakes the overseer, how little of a session to read, what goes in Needs you and what in FYI, that
every question for you goes through `fleetlayer ask`, and that it never starts or closes a session without your answer.

To split Work into several documents ("Business" and "Personal", kept separate), say in the skill which sessions belong
in which.

## 3. Add the Work document

In the deck's **Settings**, under **Documents**, choose **Add a document**: name it Work, put it under the Work tab,
choose the kind **work**, and make `overseer@<machine>` its writer. Or, in the deck's container:

```sh
quietdeck-server documents-add --slug work --name Work --tab Work --kind work --writer overseer@<machine>
```

## 4. Questions go through Fleetlayer

Work is status only. When the overseer or a session needs your answer (a choice, a review, a wrap-up's stories, closing a
session), it asks with `fleetlayer ask`, and you answer on Fleetlayer's **Questions** page. The entry on Work ends with
the question's line, `<Question id="q_…"/>`, a link to answer it there, and the session's line, `<Session name="tab@machine"/>`, which the deck shows as "on machine"
with the session's menu. The overseer posts no cards, so the runner needs nothing more for it.

## 5. Blocked prompts

When a session stops on one of its own menus ("Allow this command?"), Work shows the menu as a small form. Two of
Quietdeck's Fleetlayer plugins do the work:

- **On each session's machine,** the node's plugin reads the prompt. It needs the grants `message.send` and
  `sessions.query`.
- **On the runner's machine,** the runner's plugin types your answer into the session. It needs `session.answer`.

Only the runner may answer. An answer can approve something the session wanted to do, so it goes through the same
approval as every other action, and Fleetlayer's policy enforces that.

## 6. Sessions to ignore

The overseer leaves out the triage agent, the agents the runner works for, and sessions idle for more than six hours.
For any other session that never needs you (a worker that runs jobs all day, for example), choose **Ignore this
session** from its entry's session menu. The overseer still shows an ignored session that's stuck on a prompt.

## 7. Start it

Start the overseer in a tab of its own, in its notes folder:

```sh
quietdeck session start --on <machine> --tab overseer --cwd ~/agents/overseer \
  --prompt "Read the overseer skill, then build the first Work document."
```

Open Work. Within a few minutes of a session going idle, it has an entry. The deck's `/healthz/overseer` says whether
the overseer is being woken: point your uptime checks at it.

## What to try first

- Leave a session on a permission prompt, and answer it from Work's form.
- Let a session finish, answer the overseer's question about its wrap-up on the Questions page, and watch the entry go.
- **Park** a project you won't touch this week, and **Unpark** it from the Parked section.
- Ask the overseer in the chat box under Work what a session did yesterday.
