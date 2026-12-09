// A made-up fleet for the screenshots in screens.spec.ts: fixed data at a fixed time, so a screen that hasn't changed
// gives the same picture on every run. Every name, address and story here is invented.
import type { AuthState } from "../src/types/AuthState";
import type { Board } from "../src/types/Board";
import type { BoardRow } from "../src/types/BoardRow";
import type { ActionRecord } from "../src/types/ActionRecord";
import type { Card } from "../src/types/Card";
import type { DeckInfo } from "../src/types/DeckInfo";
import type { Document } from "../src/types/Document";
import type { History } from "../src/types/History";
import type { Inbox } from "../src/types/Inbox";
import type { MailBadges } from "../src/types/MailBadges";
import type { PingsView } from "../src/types/PingsView";
import type { ReadingRule } from "../src/types/ReadingRule";
import type { Rule } from "../src/types/Rule";
import type { RulesView } from "../src/types/RulesView";
import type { Settings } from "../src/types/Settings";
import type { SessionRow } from "../src/types/SessionRow";
import type { ThreadWatch } from "../src/types/ThreadWatch";
import type { TimelineEntry } from "../src/types/TimelineEntry";

/** The browser's clock in every shot: Tuesday 1 December 2026, 10:30 UTC. */
export const NOW = Date.parse("2026-12-01T10:30:00Z");
const ago = (min: number) => new Date(NOW - min * 60_000).toISOString();

export const auth: AuthState = { signed_in: true, setup_needed: false, signin: false };

export const settings: Settings = {
  undo_seconds: 10,
  require_filter_proposal: false,
  show_pending_count: true,
  report: true,
  chat_shortcuts: [],
};

export const info: DeckInfo = {
  version: "0.1.0",
  commit: "0000000",
  built_at: ago(60 * 24),
  started_at: ago(60 * 24),
  caller: { kind: "owner", device: "Screenshots" },
  accounts: [{ id: "personal", label: "Personal", address: "sam@example.com" }],
  boards: [],
  settings,
  solo: false,
  fleetlayer_dashboard_url: "https://fleet.example.com",
};

export const documents: Document[] = [
  {
    id: 1,
    slug: "inbox",
    name: "Inbox",
    tab: "Inbox",
    kind: "inbox",
    writer_node: null,
    writer_tab: null,
    position: 0,
  },
  {
    id: 2,
    slug: "work",
    name: "Work",
    tab: "Work",
    kind: "work",
    writer_node: "agents",
    writer_tab: "overseer",
    position: 1,
  },
];

export const badges: MailBadges = { inbox: 0, drafts: 0, sent: 0 };

function card(id: number, over: Partial<Card>): Card {
  return {
    id,
    version: 1,
    posted_by: { node: "agents", tab: "triage", session_id: null },
    state: "open",
    handoff_reason: null,
    grant_id: null,
    prepared_at: ago(20),
    rechecked_at: null,
    recheck_note: null,
    updated_at: ago(20),
    action_records: [],
    pending: null,
    account: "personal",
    thread_key: `thread-${id}`,
    last_message_ref: null,
    last_message_at: ago(25),
    refs: [],
    sender: { name: "Ellen Park", address: "ellen@example.org" },
    sender_auth: { dmarc_pass: true, dkim_pass: true },
    list_id: null,
    subject: "Coffee on Thursday?",
    summary: "Ellen asks about coffee on Thursday",
    facts: [],
    section: "actions",
    needs_agent: false,
    keep_in_inbox: false,
    reason: "",
    rule_ref: null,
    link: null,
    actions: [{ type: "archive", account: "personal", thread_id: `thread-${id}` }],
    auto_grant: null,
    ...over,
  };
}

const presence = { active: true, active_until: null, held: null, held_count: 0 };

const inboxCards = [
  card(101, {
    summary: "Ellen asks about coffee on Thursday",
    actions: [
      {
        type: "reply",
        account: "personal",
        thread_id: "thread-101",
        reply_to_message_id: "message-101",
        from: "sam@example.com",
        to: ["ellen@example.org"],
        cc: [],
        subject: "Re: Coffee on Thursday?",
        body: "Thursday works. 10am at the usual place?",
        requested_by: null,
      },
    ],
  }),
  card(102, {
    sender: { name: "City Water", address: "billing@water.example.com" },
    subject: "Your December bill",
    summary: "Water bill, paid by direct debit",
    facts: [{ label: "Amount", value: "$48.20" }],
  }),
  card(103, {
    sender: { name: "Weekly Rust", address: "news@rust.example.com" },
    subject: "This week in Rust",
    summary: "Newsletter",
    section: "archive_list",
  }),
];

const inboxMarkdown = `# Needs you

1. **Ellen asks about coffee on Thursday.** She suggests 10am.
   <Default cards="c_101">Reply that Thursday at 10 works</Default>
2. **The December water bill is $48.20,** paid by direct debit on the 12th.
   <Default cards="c_102">Archive</Default>
3. **The dentist confirmed Tuesday at 9.**
   <Default cards="c_104">Add it to the calendar</Default>
4. **Priya asked for the deck,** and you sent it from Gmail.
   <Default cards="c_105">Reply with the deck attached</Default>

---

# Archive

## Newsletters

- This week in Rust

<Default id="archive-all" cards="c_103">Archive all</Default>
`;

// Work is status only (sc-11232): each entry names its question on Fleetlayer's Questions page, and its session
// on a line of its own. No panels.
const workMarkdown = `# Decisions

1. **billing has a PR waiting for your review:** #482, the new PDF renderer. CI is green.
   <Question id="q_203"/>
   <Session name="billing@laptop"/>
2. **mobile asks which push provider to use.** It suggests the platform's own, since nothing else needs a third
   party.
   <Question id="q_204"/>
   <Session name="mobile@agents"/>
3. **search finished and wrapped up.** p95 went from 420 ms to 95 ms. It proposes two stories, then closing.
   <Question id="q_205"/>
   <Session name="search@agents"/>

# Needs you

1. **onboarding is blocked: it needs the email provider's sending key.** Create it in the provider's dashboard
   and paste it into the password manager item \`email-provider-sending-key\`.
   <Question id="q_202"/>
   <Session name="onboarding@agents"/>

## Today's tasks

- **Renew the code-signing certificate** (due today)

## FYI

- design system is converting buttons to the new tokens, about half done.
- search deployed the rebuilt index to production.
`;

function inbox(doc: Document, markdown: string, cards: Card[]): Inbox {
  return {
    actions: cards.filter((c) => c.section === "actions"),
    suggestions: [],
    archive_list: cards.filter((c) => c.section === "archive_list"),
    sent: [],
    timeline: [],
    has_later: false,
    approving: null,
    running: false,
    last_agent_at: ago(5),
    rule_offers: [],
    report: {
      id: doc.id,
      version: 3,
      markdown,
      posted_by: { node: "agents", tab: doc.writer_tab ?? "triage", session_id: null },
      created_at: ago(90),
      updated_at: ago(5),
      answers: [],
      cards_not_in_report: [],
      changes: [],
      finished: false,
      document_id: doc.id,
    },
    presence,
    finished_cards: [],
    closed_cards: [],
  };
}

// c_104 was carried out (the green check); c_105 was answered in Gmail, so it's closed without one (sc-11157).
export const inboxDoc = {
  ...inbox(documents[0], inboxMarkdown, inboxCards),
  finished_cards: [104],
  closed_cards: [105],
};
export const workDoc = inbox(documents[1], workMarkdown, []);

/** The Inbox before its first report, which offers sample mail. */
export const firstRunDoc: Inbox = { ...inboxDoc, actions: [], archive_list: [], report: null };

// The sample mail the empty Inbox loads (the deck's samples.rs), as the deck serves it.
const sample = {
  account: "sample",
  to: "you@example.com",
  posted_by: { node: "deck", tab: "samples", session_id: null },
};
const sampleMarkdown = `These are samples: made-up mail to try the Inbox with. Approving them sends nothing.

# Needs you

1. **Priya asks whether lunch on Friday works.** She suggests 12:30.
   <Default cards="c_1">Reply that Friday at 12:30 works</Default>
2. **A $12.00 receipt from Northwind Hosting,** paid by card.
   <Default cards="c_2">Label it Receipts and archive</Default>

---

# Archive

## Newsletters

- Field Notes, issue 41

<Default id="archive-all" cards="c_3">Archive all</Default>
`;
const samplesInbox = inbox(documents[0], sampleMarkdown, [
  card(1, { ...sample, sender: { name: "Priya Shah", address: "priya@example.org" }, subject: "Lunch on Friday?" }),
  card(2, { ...sample, sender: { name: "Northwind Hosting", address: "billing@northwind.example.com" } }),
  card(3, {
    ...sample,
    sender: { name: "Field Notes", address: "news@fieldnotes.example.com" },
    section: "archive_list",
  }),
]);
export const samplesDoc: Inbox = samplesInbox.report
  ? { ...samplesInbox, report: { ...samplesInbox.report, posted_by: sample.posted_by, sample: true } }
  : samplesInbox;

function row(tab: string, node: string, over: Partial<BoardRow>): BoardRow {
  return {
    node,
    session_id: `${tab}-0001`,
    tab,
    group: "working",
    title: null,
    progress: null,
    ongoing: false,
    story: null,
    story_url: null,
    pr: null,
    pr_url: null,
    updated_at: ago(10),
    summary: null,
    status_since: ago(4),
    last_work_at: ago(1),
    checkin_at: null,
    ...over,
  };
}

export const board: Board = {
  checkins: true,
  rows: [
    row("onboarding", "agents", {
      group: "waiting",
      title: "Welcome emails for new accounts",
      progress: 60,
      story: "sc-1204",
      status_since: ago(12),
    }),
    row("billing", "laptop", {
      title: "New PDF renderer for invoices",
      progress: 80,
      story: "sc-1188",
      pr: "#482",
      updated_at: ago(3),
    }),
    row("design system", "agents", { title: "Buttons on the new tokens", progress: 45, updated_at: ago(18) }),
    row("mobile", "agents", { group: "waiting", title: "Push notifications", progress: 20, status_since: ago(30) }),
    row("planning", "laptop", { title: "Planning", ongoing: true, updated_at: ago(40) }),
    row("search", "agents", {
      group: "idle",
      title: "Faster search index",
      progress: 100,
      story: "sc-1150",
      updated_at: ago(25),
      status_since: ago(22),
      last_work_at: ago(22),
    }),
  ],
};

function session(tab: string, node: string, over: Partial<SessionRow>): SessionRow {
  return {
    node,
    project: tab,
    sentence: null,
    paragraph: null,
    page: null,
    last_activity: ago(2),
    pushed_at: ago(1),
    node_online: true,
    links: [],
    closed_at: null,
    ended: null,
    prompt: null,
    session_id: `${tab}-0001`,
    agent: "claude",
    workspace: null,
    tab,
    address: null,
    cwd: `/home/sam/code/${tab.replace(/ /g, "-")}`,
    status: "working",
    status_changed_at: ago(4),
    resume_command: null,
    running: true,
    open_url: null,
    opens_in: "herdr",
    ...over,
  };
}

export const sessions: SessionRow[] = [
  session("onboarding", "agents", {
    status: "blocked",
    sentence: "Waiting for the email provider's sending key.",
    status_changed_at: ago(12),
  }),
  session("billing", "laptop", { sentence: "Fixing the last review comment on the PDF renderer." }),
  session("design system", "agents", { sentence: "Converting buttons to the new colour tokens." }),
  session("mobile", "agents", {
    status: "idle",
    sentence: "Asked which push provider to use.",
    status_changed_at: ago(30),
  }),
  session("planning", "laptop", { agent: "codex", sentence: "Writing next week's plan." }),
  session("search", "agents", {
    status: "done",
    sentence: "Shipped the rebuilt index; p95 is down to 95 ms.",
    status_changed_at: ago(22),
  }),
];

/** The agents that write the Inbox and Work, running, for every screen but Sessions (whose list stays as above). */
export const runningSessions: SessionRow[] = [
  ...sessions,
  session("triage", "agents", { status: "idle", sentence: "Triaged the morning's mail.", status_changed_at: ago(5) }),
  session("overseer", "agents", { status: "idle", sentence: "Updated Work.", status_changed_at: ago(6) }),
];

/** A new solo deck with a setup problem (sc-11181): gog has no Google OAuth client yet, Claude Code isn't signed
 * in, and the agent that wrote the report isn't running. The first problem is gog's own multi-line error. */
export const soloInfo: DeckInfo = { ...info, solo: true };
export const soloHealth = {
  ok: false,
  problems: [
    "Mail check failing: Personal: gog gmail messages search failed (exit 1): OAuth client credentials missing " +
      "(OAuth client ID JSON).\nDownload from: https://console.cloud.google.com/apis/credentials (Create Credentials " +
      "→ OAuth client ID → Desktop app → Download JSON)\nThen run: gog auth credentials <credentials.json> " +
      "(expected at /home/sam/.config/gogcli/credentials.json)",
    "Agent's last turn failed 3 min ago: the turn ended in an error: Not logged in · Please run /login",
  ],
  runner: null,
};

function rule(id: number, over: Partial<Rule>): Rule {
  return {
    id,
    mode: "strict",
    instruction: null,
    criteria: { account: null, from_address: null, from_domain: null, subject_contains: null, list_id: null },
    action_template: { types: ["archive"], target: null },
    session_ref: null,
    project: null,
    topic: null,
    known_sender_domains: [],
    status: "active",
    archived_reason: null,
    match_count: 0,
    last_matched_at: null,
    created_from_card_id: null,
    builtin: false,
    ...over,
  };
}

/** The Rules screen: two rules in use, one archived, and the projects' policies from deck.yaml (sc-11706). */
export const rulesView: RulesView = {
  rules: [
    rule(1, {
      mode: "fuzzy",
      instruction: "Archive receipts that were paid by direct debit",
      known_sender_domains: ["water.example.com"],
      match_count: 12,
      last_matched_at: ago(60 * 26),
    }),
    rule(2, {
      criteria: {
        account: "personal",
        from_address: null,
        from_domain: null,
        subject_contains: null,
        list_id: "news.rust.example.com",
      },
      action_template: { types: ["archive", "mark_read"], target: null },
      match_count: 40,
      last_matched_at: ago(90),
    }),
    rule(3, {
      criteria: {
        account: null,
        from_address: "alerts@uptime.example.com",
        from_domain: null,
        subject_contains: "is down",
        list_id: null,
      },
      action_template: { types: ["forward"], target: { node: "agents", tab: "onboarding", session_id: null } },
      status: "archived",
      archived_reason: "the uptime checks moved to the status page",
    }),
  ],
  policies: [
    {
      name: "home",
      dirs: ["/home/sam/code/home"],
      accounts: ["personal"],
      automatic: ["archive", "mark_read", "label"],
    },
    { name: "billing", dirs: ["/home/sam/code/billing"], accounts: [], automatic: [] },
  ],
  session_starts_per_day: 6,
};

export const readingRules: ReadingRule[] = [
  {
    id: 1,
    enabled: true,
    match_count: 3,
    last_matched_at: ago(60 * 5),
    name: "Critical alerts",
    source: "matrix",
    account: "Infrastructure Alerts",
    from: null,
    text_regex: "(?i)\\(critical\\)",
    label: null,
  },
];

export const watches: ThreadWatch[] = [
  {
    id: 1,
    account: "personal",
    thread_key: "thread-101",
    subject: "Coffee on Thursday?",
    created_at: ago(45),
    active: true,
  },
];

export const pings: PingsView = {
  weekly_budget: 5,
  last_week: 1,
  pings: [
    {
      id: 1,
      sent_by: { node: "agents", tab: "onboarding", session_id: null },
      title: "Sending key needed",
      body: "Welcome emails are blocked until the email provider's sending key is in the password manager.",
      link: null,
      reason: "New accounts get no welcome email until it's there.",
      account: null,
      sent_at: ago(60 * 3),
      result: "Delivered to 1 device",
      feedback: null,
      feedback_at: null,
      feedback_picked_up_at: null,
    },
  ],
};

function record(id: number, cardId: number, action: ActionRecord["action"], over: Partial<ActionRecord>): ActionRecord {
  return {
    id,
    card_id: cardId,
    card_version: 1,
    seq: 0,
    action,
    status: "done",
    run_by: "runner",
    outcome: null,
    error: null,
    started_at: ago(30),
    finished_at: ago(30),
    ...over,
  };
}

function entry(id: number, min: number, over: Partial<TimelineEntry>): TimelineEntry {
  return {
    id,
    account: "personal",
    kind: "auto_action",
    source: "runner",
    refs: [],
    text: "",
    count: 1,
    created_at: ago(min),
    read_at: ago(min),
    ...over,
  };
}

const archive = (thread: string) => ({ type: "archive" as const, account: "personal", thread_id: thread });

/** History's Actions view (sc-11706): today and yesterday, cards done and failed, and the runner's automatic
 * actions. */
export const history: History = {
  since: ago(60 * 24 * 7),
  until: ago(0),
  cards: [
    card(201, {
      state: "done",
      updated_at: ago(35),
      sender: { name: "Ellen Park", address: "ellen@example.org" },
      subject: "Coffee on Thursday?",
      action_records: [
        record(1, 201, inboxCards[0].actions[0], { run_by: "agent", finished_at: ago(35) }),
        record(2, 201, archive("thread-201"), { seq: 1, finished_at: ago(35) }),
      ],
    }),
    card(202, {
      state: "done",
      updated_at: ago(40),
      sender: { name: "Weekly Rust", address: "news@rust.example.com" },
      subject: "This week in Rust",
      action_records: [1, 2, 3, 4].map((i) => record(10 + i, 202, archive(`thread-20${i}`), { seq: i })),
    }),
    card(203, {
      state: "failed",
      updated_at: ago(60 * 20),
      sender: { name: "Northwind Hosting", address: "billing@northwind.example.com" },
      subject: "Your receipt",
      action_records: [
        record(
          20,
          203,
          { type: "label", account: "personal", thread_id: "thread-203", add: ["Receipts"], remove: [] },
          { status: "failed", error: "the label Receipts doesn't exist", finished_at: ago(60 * 20) },
        ),
      ],
    }),
  ],
  entries: [
    entry(1, 15, { text: "Archived “Your December bill” from City Water (rule: receipts paid by direct debit)" }),
    entry(2, 60 * 3, { kind: "session_resumed", source: "deck", text: "Resumed onboarding on agents" }),
    entry(3, 60 * 22, { text: "Archived a newsletter from Weekly Rust", count: 3 }),
  ],
  comments: [],
  snapshots: [],
};
