// What the site publishes from docs/, in sidebar order. A doc not listed here (or in `unpublished`) gets a warning
// at build time, so a new doc isn't forgotten.
// Adapted from Fleetlayer's site (Apache 2.0): see NOTICE.
export const repo = "https://github.com/QuietdeckAI/quietdeck";

// Every docs page is published under /docs/ (quietdeck.ai's root is for the product), as on Fleetlayer's site. The
// repo's docs/ folder and its relative links don't change: docs/work.md is /docs/work/ and /docs/work.md.
export const docsBase = "docs";

export const site = {
  url: "https://quietdeck.ai",
  title: "Quietdeck",
  // The meta description of the homepage and of every page without its own (search results show about 160 characters).
  description:
    "An Inbox, Work and Status your AI agents keep up to date: every email sorted into decisions, and what each agent is doing. Nothing happens until you approve it.",
  summary:
    "Quietdeck gives you three pages your AI agents keep up to date: an Inbox that sorts every email into decisions and things to archive, Work with what your agents are waiting on you for, and Status with what each agent is doing and how close it is to shipped. Nothing happens until you approve it. Start with Quietdeck solo on your own computer, with your Gmail and Claude Code. Open source (Apache 2.0), self-hosted.",
  // Working files that stay in the repo only. An entry ending in "/" leaves out a whole folder.
  unpublished: ["guides-to-write", "drafts/"],
};

// Pages that moved: old slug to new. Their old addresses (/docs/<old>/, /docs/<old>.md and the root ones) redirect, so
// links in older messages, agent instructions and other sites keep working, anchors included.
export const moved = {
  "getting-started": "run-your-own-deck",
};

// file: path under docs/ without .md. group: the sidebar group. label: a shorter sidebar name (the page keeps its
// own title). description: overrides the first sentence of the page.
export const pages = [
  { file: "solo", group: "Start here", label: "Getting started" },
  { file: "solo-security", group: "Start here", label: "How solo keeps mail safe" },
  { file: "solo-reference", group: "Start here", label: "solo.yaml and commands" },
  { file: "concepts", group: "Start here", label: "How Quietdeck works" },
  { file: "work", group: "Start here", label: "Work: what your agents are doing" },
  {
    file: "run-your-own-deck",
    group: "A deck for many machines",
    label: "Run your own deck",
    description: "The full Quietdeck: a deck on a server of your own, and agents on every machine you use.",
  },
  { file: "secrets-management", group: "A deck for many machines", label: "Secrets for agents" },
  { file: "agent-instructions", group: "A deck for many machines", label: "Instructions for agents" },
  { file: "executor", group: "A deck for many machines", label: "Executor and the runner" },
  { file: "guides/while-you-read", group: "Guides", label: "While you read, nothing lands" },
  { file: "guides/archive-in-gmail", group: "Guides", label: "Archive in Gmail" },
  { file: "guides/spam-and-phishing", group: "Guides", label: "Spam and phishing" },
  { file: "guides/headless-agent-one-cli", group: "Guides", label: "Untrusted mail, one command" },
  { file: "guides/localhost-web-app", group: "Guides", label: "Localhost isn't safe by itself" },
  { file: "guides/mail-through-gog", group: "Guides", label: "Gmail through gog" },
  { file: "guides/triage-agent-own-user", group: "Guides", label: "Triage on its own Unix user" },
  { file: "guides/agents-messaging", group: "Guides", label: "Agents messaging each other" },
  { file: "guides/alerts-to-owners", group: "Guides", label: "Alerts to the agent that owns them" },
  { file: "guides/matrix-source", group: "Guides", label: "Matrix messages" },
  { file: "guides/move-a-session", group: "Guides", label: "Move a session to another machine" },
  { file: "guides/propose-approve", group: "Guides", label: "Agents propose, you approve" },
  { file: "guides/with-fleetlayer", group: "Guides", label: "On Fleetlayer" },
  { file: "guides/overseer", group: "Guides", label: "Set up an overseer" },
  { file: "api", group: "Reference", label: "API" },
  { file: "configuration", group: "Reference", label: "Configuration" },
  { file: "orchestrators", group: "Reference", label: "Orchestrators" },
  { file: "claude-code-messaging", group: "Reference", label: "Claude Code messaging" },
];
