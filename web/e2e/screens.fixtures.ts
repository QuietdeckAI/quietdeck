// A made-up fleet for the screenshots in screens.spec.ts: fixed data at a fixed time, so a screen that hasn't changed
// gives the same picture on every run. Every name, address and story here is invented.
import type { AuthState } from "../src/types/AuthState";
import type { Board } from "../src/types/Board";
import type { BoardRow } from "../src/types/BoardRow";
import type { Card } from "../src/types/Card";
import type { DeckInfo } from "../src/types/DeckInfo";
import type { Document } from "../src/types/Document";
import type { Inbox } from "../src/types/Inbox";
import type { MailBadges } from "../src/types/MailBadges";
import type { Settings } from "../src/types/Settings";
import type { SessionRow } from "../src/types/SessionRow";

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

---

# Archive

## Newsletters

- This week in Rust

<Default id="archive-all" cards="c_103">Archive all</Default>
`;

export const workCard = card(412, {
  posted_by: { node: "agents", tab: "overseer", session_id: null },
  account: "sessions",
  thread_key: "search@agents",
  sender: null,
  subject: "search finished",
  summary: "search finished and wrapped up",
  actions: [{ type: "session", op: "close", to: { node: "agents", tab: "search", session_id: null }, text: null }],
});

const workMarkdown = `# Decisions

1. **\`billing\` has a PR waiting for your review:** #482, the new PDF renderer. CI is green.
   <Ask id="billing-review" options="Approved|Needs changes" other session="billing@laptop">Your review</Ask>
2. **\`mobile\` asks which push provider to use.** It suggests the platform's own, since nothing else needs a third
   party.
   <Ask id="mobile-push" session="mobile@agents">Which push provider should \`mobile\` use?</Ask>
3. **\`search\` finished and wrapped up.** p95 went from 420 ms to 95 ms. It proposes two stories, then closing.
   <Default cards="c_412" session="search@agents">Create both stories, then close the session</Default>

# Needs you

1. **\`onboarding\` is blocked: it needs the email provider's sending key.** Create it in the provider's dashboard
   and paste it into the password manager item \`email-provider-sending-key\`.
   <Ask id="onboarding-key" options="Done" session="onboarding@agents">Done when the key is in the item</Ask>

## Today's tasks

- **Renew the code-signing certificate** (due today)

## FYI

- \`design system\` is converting buttons to the new tokens, about half done.
- \`search\` deployed the rebuilt index to production.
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
  };
}

export const inboxDoc = inbox(documents[0], inboxMarkdown, inboxCards);
export const workDoc = inbox(documents[1], workMarkdown, [workCard]);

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
