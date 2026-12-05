// The screenshots on /screenshots/, from VisualCI's public gallery of this repo's project (visualci.yml, `gallery:`):
// the approved shots on main, each at a stable URL that updates when a change is approved. visualci-astro-gallery reads
// the manifest at build time and fails the build when it can't, so the page never ships without its screenshots.
// https://visualci.com/docs/gallery/
//
// A shot's name says how it pairs: `<group folder>/<screen>/<width>-<light|dark>`, from the deck's screen tests
// (web/e2e/screens.spec.ts: web/…, at 1440 and 390) and the iPhone app's (ios/…, at 402). Light and dark are separate
// shots; a screen with only one theme fails the build.

import type { LoadOptions } from "visualci-gallery/render";

const MANIFEST = "https://app.visualci.com/g/docspring/quietdeck.json";

// Titles, captions and order for the screens we know; anything new comes after them, under its own name.
const KNOWN: Record<string, [string, string]> = {
  "web/inbox": ["Inbox", "Every email sorted into decisions for you and things to archive, each with what the agent proposes."],
  "web/work": ["Work", "What your agents need from you, most urgent first: questions, approvals, reviews and anything due soon."],
  "web/status": ["Status", "What each agent is doing and how close it is to shipped."],
  "web/sessions": ["Sessions", "Every agent session on every machine, and what it last said."],
  "ios/inbox": ["Inbox", "Decide on your email from your phone: approve, change or archive."],
  "ios/work": ["Work", "What your agents need from you, in the order it matters."],
  "ios/status": ["Status", "Each agent's progress at a glance."],
  "ios/sessions": ["Sessions", "Every session, and a tap to read or answer it."],
  "ios/focus": ["Focus", "Everything waiting on you, one item at a time: answer it, approve it, then swipe to the next."],
  "ios/signin": ["Signing in", "Sign in to your own deck with a passkey or Fleetlayer's sign-in, or look around a demo deck."],
  "ios/settings": ["Settings", "Light or dark, how long Approve waits before it sends, and which phones are signed in to your deck."],
};
// The groups in the order the page shows them; a group VisualCI adds later comes after these.
const GROUPS = ["Web", "iOS"];

/** The gallery component's options: titles, captions and order for the screens we know (anything new comes after
 * them, under its own name), and the groups' order. */
export const gallery: LoadOptions = {
  manifest: MANIFEST,
  title: null,
  screens: Object.fromEntries(Object.entries(KNOWN).map(([key, [title, caption]]) => [key, { title, caption }])),
  order: Object.keys(KNOWN),
  groupOrder: GROUPS,
  groups: { iOS: { title: "The iPhone app" }, Web: { title: "The deck" } },
  // The "Screenshots by VisualCI" line under the gallery (off by default since visualci-gallery 0.3.0).
  credit: true,
  // A "New" badge on recently changed screens: off on our own galleries (Nathan, sc-9560).
  newBadges: false,
};
