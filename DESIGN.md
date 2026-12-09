# Design

How Quietdeck looks, reads and behaves on every surface: the deck's web app (`web/`), the phone app
(`apps/mobile/`), quietdeck.ai and its docs (`site/`), and what the CLI prints. Read this before you design or change
anything a person sees, and run its checklist before you call it done. It wins over anything general in a design
skill, and loses only to what Nathan asked for himself.

Quietdeck exists so its person can leave the screen. The deck should feel the same: calm, nothing to learn before it's
useful, and nothing asking for attention that hasn't earned it.

## The rules in one screen

1. **One idea per screen.** Its purpose fits in one sentence, and nothing on it argues with that sentence.
2. **One primary action.** On the Inbox that's Approve All. Work is status only, with nothing to approve: its questions
   are answered on Fleetlayer's Questions page. Everything else is a secondary button or a text link.
3. **Notices are toasts, never lines in the page** (Nathan, 25 Nov 2026: "they belong in toasts"). A condition that
   lasts gets a sticky toast with its one action, and an event gets a timed toast. Each says the fact plus the action,
   with no explanation.
4. **Subtract first.** A change that only adds needs a reason, and the commit says what it removed.
5. **Count it.** A change to a flow gives its steps, fields, waits and new words in the commit. None may grow.
6. **The empty, loading and error states are designed**, not left to fall out of the demo.
7. **The reader's words**, from the table below.
8. **One string on every surface:** the web app, the phone app, the site and the CLI say a thing the same way.

## Words

A person new to Quietdeck meets these words and no others, on the homepage, the docs' first pages, the empty states
and the apps' first screens:

| Say | Not (until they go looking) |
|---|---|
| Inbox | triage report, inbox document |
| Work | overseer document, report 23 |
| Status | board, check-ins |
| card | action, item |
| Approve All | batch, apply |
| undo window | settle window, grace period |
| agent, session | tab, harness, Claude session |
| machine, computer | node |
| your deck | server, instance |
| sign in with a passkey | WebAuthn, ceremony |
| rule ("do this without asking") | policy, auto-approve |

The Settings screens, the API reference and the CLI's admin commands use the precise terms (node, writer, runner,
document).

- **Labels in the UI, sentences in the docs.** No marketing adjectives on product screens.
- **The homepage says what you get, not how it works** (Nathan, 30 Nov 2026: "show the value, not how it works").
  Rules, stages and thresholds go in the docs.
- **A session is named as the person sees it:** the tab name in the ink colour, with `@machine` in neutral grey, in sans.
  Mono only when it's a command or a path. Name it once: a Work entry's title names the session in plain sans, and the
  `<Session>` line under it says only "on machine" beside the terminal icon, with the session's menu.

## The system

The tokens live in code. Use one by name, and put a new value into the token block first, under a name:

- `web/src/app.css` (`@theme`) for the deck;
- `site/src/styles/tokens.css` for quietdeck.ai;
- `apps/mobile/.../ui/Design.kt` for the phone, converted from the web's OKLCH.

**Palette:** "still water at dusk". It's dark by default, with a light theme designed rather than inverted. Every
screen is checked in both.

**Colour.**
- **Paper, ink, rules:** `paper`, `paper-2` and `paper-3` for surfaces, from the page up to raised; `rule` and
  `rule-strong` for borders; `ink`, `muted` and `neutral` for text, from the main text to the quietest.
- **The accent** (the DocSpring logo's blue) is one signal: the primary button, links, the selected tab and focus.
  Never decoration. On light paper, accent text uses `accent-text`.
- **State colours mean state.** `ok` means done or running well; `busy` means working, or waiting on you; `danger` is
  only for failures and destructive actions, with `danger-wash` behind it.

**Type.**
- **Geist** for text.
- **Newsreader** for headings and the wordmark. Headings are never italic.
- **Geist Mono** only for code, commands, paths and keys.
- The sizes are `--text-xs` to `--text-2xl` and nothing in between. Body text is `--text-base` (15 px).

**Shape and depth.**
- **Radii:** `--radius-sm` for small controls, `--radius-md` for fields, buttons and cards, `--radius-lg` for panels
  and sheets.
- **Depth:** cards sit on rules, not shadows. One shadow is for floating things (menus, the select's list, toasts).

**Motion.**
- **Curves and durations:** `--ease-out` for what arrives, `--ease-in` for what leaves; `--dur-quick` for hover and
  press, `--dur-base` for changes, `--dur-arrive` for arrivals.
- **What moves:** transform and opacity only. Motion explains a change and never decorates.
- **Reduced motion** softens incidental motion, such as an arrival slide. It never stops an animation Nathan asked
  for (the Approve All sheen) or a spinner: those always animate (25 Nov 2026).

## Components

One of each, in `web/src/components/ui/` and its phone counterpart in `apps/mobile/.../ui/`. A new variant needs a
reason in its commit and a row here.

| Component | Use | Rules |
|---|---|---|
| `Button variant="primary"` | The screen's one main action | One per screen or panel. A verb, with its object where it isn't obvious ("Approve All", "Send to triage") |
| `Button` (secondary) | Other actions | Beside the primary, never instead of it |
| `Button variant="quiet"` | Cancel, dismiss, a toolbar icon | Looks like text until hovered |
| `Button variant="danger"` | Removing or stopping something | Does it and offers Undo; asks first only when it can't be undone |
| `Input`, `Textarea` | Typing | Share `fieldClass`. `Input` is 40 px tall, as `Button` is at `md` |
| `Select` | Picking one value of several | Never a native `<select>` (`scripts/lint select`). `size="sm"` beside small buttons |
| `Switch` | A setting that's on or off | Takes effect at once, with no Save button |
| `DropdownMenu` | A menu of actions on one thing (a card's, a session's) | Not for choosing a value: that's `Select` |
| Toast (`notify` in `web/src/lib/notes.ts`) | Every notice, error and "Sent." | A timed toast never claims more than happened. One stack on every screen, at the reading column's top right under the header (`Toasts` in `web/src/components/Toasts.tsx`): sticky ones (a lasting condition, with its one action) first, timed ones under them. At most 4 |
| Card | One thing to approve or answer | Rule border, `--radius-md`, no shadow. One that acts as the person shows exactly what it will send (below) |

## Feedback, honesty and trust

Quietdeck acts for its person: it sends mail, replies and approves as them. So what it says about that has to be true.

- **"Sent." only once the other side has it.** Until then it's "Sending…". A failure is "Not sent", with the reason and
  Retry. The same goes for Approved, Saved and Answered.
- **Feedback matches the wait.** Nothing for an instant change; the button's own busy state for a second or two; for
  longer, a sticky toast that says what's happening and becomes the result.
- **Nothing typed is lost.** A draft (an answer, a chat message, a rule being edited) survives a reload, a restart, a
  lapsed sign-in and a dropped connection. What couldn't be sent waits in the outbox and says so.
- **A card that acts as the person shows exactly what it will send** (the recipient, the subject and the full text) in
  Quietdeck's own frame. Text that came from outside (an email, a webhook, another agent's message) is marked as
  outside data and never styled as Quietdeck's own words or controls. That keeps the Inbox safe from a crafted email.
- **Real numbers or none:** counts, times and progress come from the deck, never estimates dressed as facts.

## Limits

- **Navigation:** at most about 7 tabs at one level. Today there are more (Inbox, Work, Status, Focus, Drafts, Sent,
  Sessions, History, Rules, Settings), and that's debt: a new screen goes under an existing tab or Settings, and a
  change to the header should leave fewer tabs.
- **Product screens:** what needs the person fits the first screen at 1440x900 and at 390 wide.
- **Words on a screen:** short explanatory sentences only where something would otherwise be misread. Nathan cuts the
  rest ("They come in when you stop reading." was removed).
- **No uppercase eyebrow labels over headings.**

## Empty, loading and error states

- **Nothing waiting is one quiet line** ("Nothing needs you."), not an empty card or an illustration.
- **An empty screen says what will appear there** in one sentence, and at most one line on how to fill it. It shows
  one action or one command, in a code line with a copy button.
- **Loading** shows what was there before (the phone keeps the last copy of each report) with the small activity
  spinner beside the menu. It's never a spinner over a blank page.
- **An error** says what happened and the one thing to do, in a toast, with Retry where that helps.
- **These states are in VisualCI** (`web/e2e/screens.spec.ts`, the phone's screenshot tests) next to the full demo.

## Surfaces

- **Web:** these tokens and components, with VisualCI on Inbox, Work, Status, Sessions, History and Rules at 1440
  and 390, light and dark (AGENTS.md, "VisualCI").
- **Phone:** Compose Multiplatform, drawn to match the web (the same palette, fonts and words) rather than stock
  Material. Its screenshots go through VisualCI's `ios` builds.
- **Site:** quietdeck.ai shares the palette and fonts. One promise in the hero, real screenshots from the demo deck,
  and the value over the mechanics.
- **CLI:** output names things the way the screens do (Inbox, card, session), and messages give the fact plus the
  next step.

## The checklist

Run it before calling a visible change done, and say in the commit or PR that you did:

1. One idea, and its sentence is the headline.
2. One primary action, and it's obvious.
3. Empty, one-item, loading and error states are designed, and screenshotted where screens are tested.
4. The reader's words: nothing from the "Not" column on a screen a newcomer sees.
5. One string on every surface: web, phone, site and CLI.
6. Counted: steps, fields, waits and new words are in the commit, and none grew.
7. Subtracted: the commit says what was removed.
8. Within the limits and honest: no new tab, one of each component, mono only for code, notices as toasts, "Sent." only
   once it has been.
9. The real product is the picture (screenshots from the demo deck, never mock art).
10. Looked at, not assumed: screenshots at 390 and 1440, light and dark.
11. Held next to a reference (the same kind of screen from a product that does it well), with the difference noted.
12. Reviewed by someone other than its builder: send the commit and the VisualCI build to
    `fleetlayer craftsman@agents`.
