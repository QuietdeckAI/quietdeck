//! The node protocol (one WebSocket the node opens to the deck), the local socket protocol (the CLI, the MCP
//! headers helper and the menu bar app talking to their machine's node), and session tokens.
//!
//! Both directions carry requests with an `id` the answer echoes. Requests are never retried by the sender: a
//! delivery that fails fails at once, and a reconnect starts clean. A node remembers the IDs of recent deliveries
//! and refuses a repeat, so nothing is ever put in front of a session twice.

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::action::{ActionType, SessionRef};
use crate::card::ActionReport;
use crate::directory::{SessionEnd, SessionInfo, SessionResume, SessionStart, TranscriptHit};
use crate::relay::{Delivery, DeliveryKind};
use crate::summary::{Catchup, SummaryEvent};
use crate::usage::AccountUsage;

/// Bumped when a frame changes incompatibly. The deck refuses a node with another version, with a message saying
/// which side to upgrade.
pub const PROTOCOL_VERSION: u32 = 1;

/// In [`DeckFrame::Welcome`]'s `features`: the deck takes [`NodeFrame::RunnerHealth`]. A node sends that frame only to
/// a deck that lists it, so either side can be upgraded first.
pub const FEATURE_RUNNER_HEALTH: &str = "runner_health";

/// In [`DeckFrame::Welcome`]'s `features`: the deck takes [`NodeFrame::Prompt`] (a blocked session's prompt) and sends
/// [`DeckRequest::AnswerPrompt`].
pub const FEATURE_PROMPTS: &str = "prompts";

/// How the runner and its agent are doing, for Quietdeck solo's health check and the Inbox's warning.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunnerHealth {
    /// The last mail check in which every account was read.
    #[ts(type = "string | null")]
    pub mail_ok_at: Option<Timestamp>,
    /// The last mail check, whatever happened.
    #[ts(type = "string | null")]
    pub mail_checked_at: Option<Timestamp>,
    /// What went wrong in the last check ("Personal: gog isn't installed…"), when something did.
    #[serde(default)]
    pub mail_error: Option<String>,
    /// A headless agent's last turn that ended well, and its last failure since then. None for an agent in a tab,
    /// whose turns the runner doesn't see.
    #[ts(type = "string | null")]
    pub agent_ok_at: Option<Timestamp>,
    #[ts(type = "string | null")]
    pub agent_failed_at: Option<Timestamp>,
    pub agent_error: Option<String>,
    /// Since when the runner's wake-ups haven't reached its agent (retried on every check), and the last error. None
    /// while they get through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "string | null")]
    pub wake_failing_since: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_error: Option<String>,
}

/// Node → deck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum NodeFrame {
    /// The first frame after connecting.
    Hello {
        protocol: u32,
        version: String,
        runner: Option<RunnerInfo>,
    },
    /// Every session on the machine. Replaces what the deck has for this node.
    Sessions {
        sessions: Vec<SessionInfo>,
    },
    /// One session changed (herdr's status event, a new tab, a rename).
    Session {
        session: SessionInfo,
    },
    /// The tab closed or the agent's process exited (herdr's close events). A session that goes away without one
    /// (herdr stopped) comes as a `session` with `running: false` instead.
    SessionClosed {
        session_id: String,
        #[ts(type = "string")]
        at: Timestamp,
        #[serde(default)]
        ended: Option<SessionEnd>,
    },
    Summary {
        event: SummaryEvent,
    },
    Usage {
        accounts: Vec<AccountUsage>,
        #[ts(type = "string")]
        at: Timestamp,
    },
    Request {
        id: u64,
        request: NodeRequest,
    },
    Response {
        id: u64,
        reply: Reply,
    },
    /// The runner's health, after each mail check, only to a deck whose welcome lists [`FEATURE_RUNNER_HEALTH`].
    RunnerHealth {
        health: RunnerHealth,
    },
    /// A session's blocked prompt, as Fleetlayer reads it, or None once it's gone. Only to a deck whose welcome lists
    /// [`FEATURE_PROMPTS`].
    Prompt {
        session_id: String,
        prompt: Option<crate::directory::BlockedPrompt>,
    },
}

/// What a node with its runner on tells the deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct RunnerInfo {
    pub eligible: Vec<ActionType>,
    /// The session that gets wake-ups, hand-offs and error reports: a tab on the runner's own node, or
    /// `<tab>@<node>` for an agent on another node (a runner kept under a Unix user the agent can't read).
    pub agent_tab: String,
    pub accounts: Vec<String>,
    /// Every agent the runner works for, `agent_tab` first: it carries out their approved cards and hands each card
    /// it can't back to the agent that posted it. Empty from a node older than the list: `agent_tab` alone.
    #[serde(default)]
    pub agent_tabs: Vec<String>,
}

/// `tab@node` as (node, tab), or a plain tab on `runner_node`.
fn parse_agent(spec: &str, runner_node: &str) -> (String, String) {
    match spec.rsplit_once('@') {
        Some((tab, node)) if !tab.is_empty() && !node.is_empty() => (node.to_string(), tab.to_string()),
        _ => (runner_node.to_string(), spec.to_string()),
    }
}

impl RunnerInfo {
    /// The agent that gets wake-ups and the mail watch's reports, as (node, tab), given the runner's own node.
    pub fn agent(&self, runner_node: &str) -> (String, String) {
        parse_agent(&self.agent_tab, runner_node)
    }

    /// Every agent it works for, as (node, tab), the main one first.
    pub fn agents(&self, runner_node: &str) -> Vec<(String, String)> {
        let mut out = vec![self.agent(runner_node)];
        for spec in &self.agent_tabs {
            let a = parse_agent(spec, runner_node);
            if !out.contains(&a) {
                out.push(a);
            }
        }
        out
    }
}

/// Deck → node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum DeckFrame {
    /// The answer to `hello`: the name the deck knows this node by (from its token).
    Welcome {
        node: String,
        /// What this deck takes beyond the protocol version ([`FEATURE_RUNNER_HEALTH`]). Older decks send none.
        #[serde(default)]
        features: Vec<String>,
    },
    /// The deck can't take this node (wrong protocol version). The node logs it and stops reconnecting.
    Refused {
        reason: String,
    },
    Request {
        id: u64,
        request: DeckRequest,
    },
    Response {
        id: u64,
        reply: Reply,
    },
}

/// What the node asks the deck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "snake_case")]
#[ts(export)]
pub enum NodeRequest {
    /// A short-lived session token for a caller on this machine. `session` is None for a plain shell.
    MintToken { session: Option<TokenSession> },
    /// The runner: every released decision on its agent's cards that nobody has claimed or been handed yet.
    /// Answers `Vec<Released>`.
    RunnerTake,
    /// The runner's sorting of what it took: the decisions it carries out itself, and the ones it hands to the agent
    /// with a reason each. Answers `()`.
    RunnerSort { claims: Vec<i64>, handoffs: Vec<Handoff> },
    /// The runner, just before carrying an action out. Refused once Stop has been pressed. Answers the
    /// [`crate::card::ActionRecord`] as the deck has it now.
    ActionStart { action_id: i64 },
    /// The runner's results. Answers `Vec<ReportReceipt>`.
    ActionsReport { reports: Vec<ActionReport> },
    /// The runner: pass a forward (or another delivery) to a session by address, through the relay. Answers
    /// [`Delivered`].
    Relay { to: String, kind: DeliveryKind, body: String },
    /// The runner: an approved `new_session` on whichever machine it names (flow 3.15). Answers
    /// [`crate::directory::SessionStarted`].
    StartSession { spec: SessionStart },
    /// The runner: an approved `resume` of one session by its ID, on the machine it ran on. Answers
    /// [`crate::directory::SessionStarted`].
    ResumeSession { node: String, session_id: String, tab: String, cwd: String },
    /// The runner: an approved `session` close of `tab@node`. Answers `()`.
    CloseSession { session: String },
    /// The runner: an approved `session` compact of `tab@node`. Answers `()`.
    CompactSession { session: String },
    /// A node that reads a chat source (Matrix): new messages for the deck to keep. Any node may send it; the deck
    /// keeps each message once, by room and ID. Answers [`crate::message::MessagesStored`].
    MessagesIngest { messages: Vec<crate::message::IncomingMessage> },
    /// The runner, for new items while the person reads the Inbox: let each through now, or hold it? Answers
    /// `Vec<crate::reading::HoldVerdict>`, one per item.
    HoldCheck { items: Vec<crate::reading::ItemFacts> },
    /// The runner: what it holds for the person's idle moment, for the Inbox's "waiting" line. Answers `()`.
    RunnerHeld { summary: Option<String>, count: u64 },
    /// The runner: messages it saw sent, for the Sent tab. Answers `()`.
    MailSent { items: Vec<crate::mail::MailItem> },
    /// The runner: every draft on one account now, replacing what the deck had, for the Drafts tab. Answers `()`.
    MailDrafts { account: String, drafts: Vec<crate::mail::MailItem> },
    /// The runner: threads that left the inbox (the person archived or deleted them in Gmail, every message checked)
    /// and threads that came back (new mail). The deck resolves each open card whose threads have all left. Answers
    /// `Vec<LeftCard>`, the cards it resolved.
    ThreadsLeftInbox {
        left: Vec<crate::mail::LeftThread>,
        #[serde(default)]
        back: Vec<crate::mail::LeftThread>,
    },
    /// The runner: every open task on the person's own board that's overdue, due soon or labelled as a bill, replacing
    /// the list the deck had (sc-9098). The deck checks each is on Work. Answers `()`.
    TasksDue { tasks: Vec<DueTask> },
}

/// A task on the person's own board that must not be forgotten: overdue, due soon, or a bill (sc-9098). Only what the
/// check needs: no description.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DueTask {
    /// The tracker's ID (`sc-8697`).
    pub id: String,
    pub title: String,
    /// The day it's due, `YYYY-MM-DD` in the person's time zone; None for a bill with no deadline set.
    #[serde(default)]
    pub deadline: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
}

/// A decision the runner hands to the agent, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct Handoff {
    pub decision_id: i64,
    pub reason: String,
    /// Set when the reason is that the runner has no handler for this action type: the deck counts it, by type only.
    #[serde(default)]
    pub no_handler: Option<ActionType>,
}

/// Whether an address is one a mail account can send as, from the runner's send-as list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct SendAsCheck {
    pub allowed: bool,
    /// Every address the account can send as.
    pub addresses: Vec<String>,
}

/// The session a token speaks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct TokenSession {
    pub session_id: Option<String>,
    pub tab: Option<String>,
    #[serde(alias = "pane")]
    pub address: Option<String>,
}

/// What the deck asks a node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "snake_case")]
#[ts(export)]
pub enum DeckRequest {
    /// Put this in front of a session now. Answers `delivered`, or an error when the session is offline.
    Deliver { delivery: Delivery },
    /// "Who has this ID?" over the raw transcripts on this machine.
    SearchTranscripts { query: String, limit: u32 },
    /// The catch-up for the transcript viewer.
    Catchup { session_id: String },
    /// Part of a session's transcript for the viewer. Answers [`crate::transcript::TranscriptPage`].
    Transcript { session_id: String, query: crate::transcript::TranscriptQuery },
    /// Start a session in a new tab. Answers [`crate::directory::SessionStarted`].
    StartSession { spec: SessionStart },
    /// Resume a session in a new tab. Answers [`crate::directory::SessionStarted`].
    ResumeSession { spec: SessionResume },
    /// Close a running session's tab. Refused over an unsent draft (an error starting with
    /// [`crate::directory::DRAFT_REFUSED`]) unless `discard_draft`, the person's choice. Sent only when true, so a node
    /// from before it still reads every other close.
    CloseSession {
        session_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        discard_draft: Option<bool>,
    },
    /// The person's answer to a session's blocked prompt, through Fleetlayer. Answers `()`, or an error saying the
    /// prompt has gone.
    AnswerPrompt { session_id: String, prompt: String, answers: Vec<crate::directory::PromptAnswer> },
    /// Interrupt a running session, as Esc does in Claude Code: it stops what it's doing and waits for input.
    InterruptSession { session_id: String },
    /// To the runner: decisions on its agent's cards were released. It takes them with `runner_take`.
    DecisionsReleased,
    /// To the runner: new messages from a chat source arrived on the deck. It counts them into its agent's next
    /// wake-up.
    MessagesArrived { channels: Vec<crate::message::ChannelCount> },
    /// To the runner: whether the person is reading the Inbox now. Sent on every change and when the runner
    /// connects. Going idle lets the held wake-up go.
    Presence {
        active: bool,
        /// Whether the person is asleep, from Fleetlayer's presence authority: while they are, the agent isn't woken
        /// (in place of `runner.quiet_hours`). None when the deck doesn't know (no presence set up, or no fresh
        /// reading), and the runner falls back to its quiet hours. Older nodes ignore it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        asleep: Option<bool>,
    },
    /// To the runner: the person pressed "Triage now": wake the agent for what it holds, even while they read.
    ReleaseHeld,
    /// To the runner: its agent finished its round (`quietdeck round done`), so the next wake-up can go.
    RoundDone,
    /// To the runner: where its mail watch is. Answers [`crate::api::RoundStatus`].
    RoundStatus,
    /// To the runner: may this account send as `from`? Answers [`SendAsCheck`].
    SendAs { account: String, from: String },
}

/// The answer to a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum Reply {
    Ok {
        #[ts(type = "unknown")]
        value: serde_json::Value,
    },
    Err {
        error: String,
    },
}

impl Reply {
    pub fn ok<T: Serialize>(value: &T) -> Reply {
        match serde_json::to_value(value) {
            Ok(value) => Reply::Ok { value },
            Err(e) => Reply::Err { error: format!("serialising the answer: {e}") },
        }
    }

    pub fn into_result<T: serde::de::DeserializeOwned>(self) -> Result<T, String> {
        match self {
            Reply::Ok { value } => serde_json::from_value(value).map_err(|e| format!("reading the answer: {e}")),
            Reply::Err { error } => Err(error),
        }
    }
}

/// The token the deck minted, as the node caches it and hands it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct MintedToken {
    pub token: String,
    #[ts(type = "string")]
    #[schemars(with = "String")]
    pub expires_at: Timestamp,
    /// Who it speaks for, as the deck will name the caller.
    pub caller: SessionRef,
}

/// What the deck reads from a session token. The node never sees inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenClaims {
    pub node: String,
    pub session_id: Option<String>,
    pub tab: Option<String>,
    #[serde(alias = "pane")]
    pub address: Option<String>,
    /// Unix seconds.
    pub exp: i64,
}

/// Answers for deliveries and searches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Delivered {
    /// Handed to the session's own messaging socket.
    Socket,
    /// Sent through the orchestrator (herdr: `herdr agent prompt`).
    #[serde(alias = "herdr")]
    Orchestrator,
    /// Handed to the runner's headless agent (Quietdeck solo), which reads it in the turn it starts or its next one.
    Headless,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TranscriptSearch {
    pub hits: Vec<TranscriptHit>,
    /// Set when the search ran out of time: transcripts last written before this weren't searched.
    #[ts(type = "string | null")]
    #[serde(default)]
    pub searched_back_to: Option<jiff::Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CatchupReply {
    pub catchup: Catchup,
}

/// One line on the node's local socket, from the CLI, the MCP headers helper or the menu bar app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LocalRequest {
    /// A session token for the caller. The node checks the claimed Claude Code process against the connecting
    /// process's ancestry before naming the session.
    Token {
        /// `CLAUDE_CODE_SESSION_ID`
        session_id: Option<String>,
        /// `CLAUDE_PID`
        claude_pid: Option<u32>,
        /// `CODEX_THREAD_ID`: Codex runs each command from its app-server with the thread's ID set, and sets no
        /// `CLAUDE_PID`. The node names the session only if its orchestrator lists that thread as a running Codex
        /// session and a `codex` process is an ancestor of the caller.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        codex_thread_id: Option<String>,
        /// The session's address, from the environment variable its orchestrator sets
        /// ([`crate::SESSION_ADDRESS_ENV`]).
        #[serde(alias = "pane")]
        address: Option<String>,
    },
    /// The node's own state, for `quietdeck ping`-style checks and the menu bar app.
    Status,
    /// The latest usage readings.
    Usage,
    /// The one-off import of claude-summarizer's history into the running node's summaries module.
    ImportSummaries { dir: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LocalResponse {
    Token { token: String, deck_url: String, expires_at: Timestamp, caller: SessionRef },
    Status(NodeStatus),
    Usage { accounts: Vec<AccountUsage> },
    Imported { records: usize },
    Err { error: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NodeStatus {
    pub name: String,
    pub deck_url: String,
    pub connected: bool,
    pub version: String,
    pub runner: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_tagged() {
        let f = NodeFrame::Request { id: 3, request: NodeRequest::MintToken { session: None } };
        let v = serde_json::to_value(&f).unwrap();
        assert_eq!(v["type"], "request");
        assert_eq!(v["request"]["op"], "mint_token");
        let back: NodeFrame = serde_json::from_value(v).unwrap();
        assert_eq!(back, f);
    }

    #[test]
    fn replies_carry_values_or_errors() {
        let r = Reply::ok(&Delivered::Socket);
        assert_eq!(r.clone().into_result::<Delivered>().unwrap(), Delivered::Socket);
        let e = Reply::Err { error: "api@laptop is offline".into() };
        assert_eq!(e.into_result::<Delivered>().unwrap_err(), "api@laptop is offline");
    }
}
