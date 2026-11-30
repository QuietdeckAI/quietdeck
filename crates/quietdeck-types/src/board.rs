//! The Status board: one row per agent with the main thing it's working on, how far along it is (0–100%, where 100%
//! is live and checked), and its Shortcut story and pull request. Agents set their own row with `quietdeck status`;
//! the deck checks in with a session that's working, or worked in the last half hour, when its row is older than
//! that.

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The stages behind the percentage, so it means the same for every agent.
pub const STAGES: &str = "0-20 understanding and planning · 20-60 building · 60 tests pass locally · 80 PR open and CI green · 90 merged · \
     95 deploying · 100 live and checked";

/// `quietdeck status`: set the caller's row. Fields left out keep their value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct BoardSet {
    /// The main task, as a short title ("Redesigned search filters for Talira").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// 0–100 by the stages in [`STAGES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// A role that never finishes (triage, the overseer): its line shows without a bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ongoing: Option<bool>,
    /// `sc-1234`, `1234` or a Shortcut story's URL; an empty string removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story: Option<String>,
    /// `owner/repo#12` or a pull request's URL (the CLI turns `12` into `owner/repo#12` from the folder's git remote);
    /// an empty string removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<String>,
    /// Nothing changed: the row is current as it is.
    #[serde(default)]
    pub same: bool,
    /// Nothing on now: the row is removed.
    #[serde(default)]
    pub clear: bool,
}

/// Where a row sits on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BoardGroup {
    /// Blocked on a prompt or question only the person can answer.
    Waiting,
    Working,
    /// Idle, with real work in the last half hour, or shipped in the last two hours.
    Idle,
}

/// One agent's row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct BoardRow {
    pub node: String,
    pub session_id: String,
    pub tab: Option<String>,
    pub group: BoardGroup,
    /// Its own title, or None before it has reported.
    pub title: Option<String>,
    pub progress: Option<u8>,
    pub ongoing: bool,
    pub story: Option<String>,
    pub story_url: Option<String>,
    pub pr: Option<String>,
    pub pr_url: Option<String>,
    /// When its row was last set (or confirmed with `--same`).
    #[ts(type = "string | null")]
    #[schemars(with = "Option<String>")]
    pub updated_at: Option<Timestamp>,
    /// Fleetlayer's one-line summary of the session, shown while it hasn't reported.
    pub summary: Option<String>,
    /// Since when it's been in its current status (working, idle, blocked).
    #[ts(type = "string")]
    #[schemars(with = "String")]
    pub status_since: Timestamp,
    /// Its last real work (a turn that wasn't just answering a check-in).
    #[ts(type = "string | null")]
    #[schemars(with = "Option<String>")]
    pub last_work_at: Option<Timestamp>,
    /// The deck's last check-in.
    #[ts(type = "string | null")]
    #[schemars(with = "Option<String>")]
    pub checkin_at: Option<Timestamp>,
}

/// `GET /board`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export)]
pub struct Board {
    /// Waiting first, then working, then idle; within each, the most recently changed first.
    pub rows: Vec<BoardRow>,
    /// Whether the deck checks in with agents (deck.yaml `status.checkins`).
    pub checkins: bool,
}
