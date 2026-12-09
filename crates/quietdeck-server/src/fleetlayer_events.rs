//! What the deck reads from Fleetlayer's event log: session status changes (`session.status`), and Matrix rooms read
//! through Fleetlayer's Matrix plugin (the node's own Matrix reader is gone, sc-8211).
//!
//! Each status change is applied to the deck's sessions (`sessions::apply_status`), so the overseer watch and the
//! Sessions screen see Fleetlayer's statuses as they change, for machines without a Quietdeck node too, and a session
//! seen working counts as new work for the overseer even when it went idle again between two of the watch's ticks.
//!
//! The deck reads the control plane's event log (`GET /v1/events?after=<id>&channel=…&wait=30`, with the read token)
//! for the channels in `QUIETDECK_FLEETLAYER_ROOM_CHANNELS`, and stores each room message (`messages::ingest`) by room ID
//! and event ID, the IDs the node's old reader used, so messages it stored before aren't kept twice. Triage's wake-ups, the
//! hold while the person reads and `quietdeck messages` don't change. The feed's position is kept in `settings`, so
//! nothing is lost while the deck restarts; the first read starts from now.

use std::time::Duration;

use quietdeck_types::message::{ChannelCount, IncomingMessage};
use quietdeck_types::node::DeckRequest;
use serde::Deserialize;

use crate::fleetlayer::Client;
use crate::state::AppState;

const CURSOR: &str = "fleetlayer.events_cursor";
/// How long each request waits for an event (Fleetlayer allows 60).
pub const WAIT_SECS: u64 = 30;
/// After a failure.
const RETRY: Duration = Duration::from_secs(60);
/// How long reading may keep failing before `/healthz/runners` says so: alerts rooms reach triage only this way once
/// Fleetlayer's channel fallback to triage is gone.
const PROBLEM_AFTER_MS: i64 = 5 * 60_000;

/// Since when (epoch ms) and why the feed can't be read; None while it reads.
static PROBLEM: std::sync::Mutex<Option<(i64, String)>> = std::sync::Mutex::new(None);

fn set_problem(why: Option<String>) {
    let mut p = PROBLEM.lock().expect("feed lock");
    match why {
        None => *p = None,
        Some(why) => *p = Some((p.as_ref().map_or_else(crate::db::now_ms, |(since, _)| *since), why)),
    }
}

/// The feed's problem once it has lasted [`PROBLEM_AFTER_MS`] at `now` (epoch ms).
pub fn problem(now: i64) -> Option<String> {
    let p = PROBLEM.lock().expect("feed lock").clone()?;
    (now - p.0 >= PROBLEM_AFTER_MS)
        .then(|| format!("Fleetlayer's event log (status and rooms): {} (for {} min)", p.1, (now - p.0) / 60_000))
}

/// The alert-path heartbeat: Alertmanager's Watchdog reaches the deck on `channel` the way alerts do, and each one
/// pushes Gatus's external endpoint, failing when `/healthz/runners` has a problem (the runner not connected, its
/// wake-ups not reaching triage, this feed unreadable). Alertmanager → Matrix → Fleetlayer → deck → runner → triage.
#[derive(Debug, Clone)]
pub struct Heartbeat {
    pub channel: String,
    url: Option<(String, String)>,
}

impl Heartbeat {
    pub fn from_env(channel: Option<&str>, url: Option<&str>, token: Option<&str>) -> Option<Heartbeat> {
        let channel = channel.map(str::trim).filter(|c| !c.is_empty())?;
        let url = match (url.map(str::trim).filter(|u| !u.is_empty()), token.map(str::trim).filter(|t| !t.is_empty())) {
            (Some(u), Some(t)) => Some((u.to_string(), t.to_string())),
            _ => {
                tracing::warn!(
                    "QUIETDECK_ALERT_HEARTBEAT_CHANNEL is set without QUIETDECK_ALERT_HEARTBEAT_URL and _TOKEN: its \
                     messages are dropped and no heartbeat is pushed"
                );
                None
            }
        };
        Some(Heartbeat { channel: channel.to_string(), url })
    }

    /// Pushes the heartbeat with the runners' health now.
    async fn push(&self, state: &AppState) {
        let Some((url, token)) = &self.url else { return };
        let (ok, error) = match crate::health::report(state, crate::db::now_ms()).await {
            Ok((ok, body)) => (ok, if ok { String::new() } else { problems(&body) }),
            Err(e) => (false, e.to_string()),
        };
        let http = reqwest::Client::builder().timeout(Duration::from_secs(10)).build();
        let res = match http {
            Ok(h) => {
                h.post(url)
                    .query(&[("success", if ok { "true" } else { "false" }), ("error", error.as_str())])
                    .bearer_auth(token)
                    .send()
                    .await
            }
            Err(e) => {
                tracing::warn!(error = %e, "can't build the heartbeat's client");
                return;
            }
        };
        match res.map(|r| r.error_for_status()) {
            Ok(Ok(_)) => tracing::info!(ok, %error, "pushed the alert-path heartbeat"),
            Ok(Err(e)) | Err(e) => tracing::warn!(error = %e, "can't push the alert-path heartbeat"),
        }
    }
}

/// Every problem in a `/healthz/runners` report, on one line.
fn problems(body: &serde_json::Value) -> String {
    let mut all: Vec<String> = vec![];
    let mut add = |v: &serde_json::Value| {
        all.extend(v.as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_string)))
    };
    add(&body["problems"]);
    for r in body["runners"].as_array().into_iter().flatten() {
        add(&r["problems"]);
    }
    all.join("; ")
}

/// One answer of the feed.
#[derive(Debug, Deserialize)]
pub struct Feed {
    #[serde(default)]
    pub events: Vec<Event>,
    /// The cursor to ask from next.
    pub next: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Event {
    pub id: i64,
    #[serde(default)]
    pub channel: String,
    pub kind: String,
    #[serde(default)]
    pub body: serde_json::Value,
    #[serde(default)]
    pub source: Option<String>,
    /// Milliseconds.
    pub at: i64,
}

/// A room message as the deck stores it, or None for an event that isn't one.
fn message(e: &Event) -> Option<IncomingMessage> {
    if e.kind != "matrix.message" && e.kind != "matrix.undecryptable" {
        return None;
    }
    let b = &e.body;
    let text = |k: &str| b[k].as_str().map(str::to_string);
    let room_id = text("roomId")?;
    Some(IncomingMessage {
        source: "matrix".into(),
        channel_name: text("room").unwrap_or_else(|| room_id.clone()),
        channel: room_id,
        // The node's reader keeps an undecryptable copy apart, so a decrypted one later is still new.
        external_id: if e.kind == "matrix.undecryptable" {
            format!("{}:undecryptable", text("eventId")?)
        } else {
            text("eventId")?
        },
        sender: text("sender")?,
        body: text("text").unwrap_or_default(),
        sent_at: jiff::Timestamp::from_millisecond(e.at).unwrap_or_else(|_| jiff::Timestamp::now()),
    })
}

/// Fleetlayer's status channel.
pub const STATUS_CHANNEL: &str = "session.status";

/// A `session.status` event's time: `statusChangedAt` (RFC 3339 or milliseconds), else the event's own.
fn status_at(e: &Event) -> i64 {
    match &e.body["statusChangedAt"] {
        serde_json::Value::String(t) => t.parse::<jiff::Timestamp>().map(|t| t.as_millisecond()).unwrap_or(e.at),
        serde_json::Value::Number(n) => n.as_i64().unwrap_or(e.at),
        _ => e.at,
    }
}

/// Applies a `session.status` event to the deck's sessions.
async fn apply_status(state: &AppState, e: &Event) -> anyhow::Result<()> {
    use quietdeck_types::AgentStatus;
    let b = &e.body;
    let (Some(node), Some(session_id)) = (b["node"].as_str(), b["sessionId"].as_str()) else { return Ok(()) };
    let status = match e.kind.strip_prefix("session.") {
        Some("working") => Some(AgentStatus::Working),
        Some("idle") => Some(AgentStatus::Idle),
        Some("done") => Some(AgentStatus::Done),
        Some("blocked") => Some(AgentStatus::Blocked),
        Some("gone") => None,
        _ => return Ok(()),
    };
    let at = status_at(e);
    crate::store::sessions::apply_status(
        &state.db,
        &state.config,
        node,
        session_id,
        b["tab"].as_str(),
        b["cwd"].as_str(),
        status,
        at,
    )
    .await?;
    if status == Some(AgentStatus::Working) {
        // Its next idle is new work for the overseer, however soon it comes.
        // Unless the turn is answering the status board's check-in.
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE overseer_told SET worked = 1 WHERE worked = 0 AND node = ? AND session_id = ? AND NOT EXISTS \
             (SELECT 1 FROM sessions s WHERE s.node = overseer_told.node AND s.session_id = overseer_told.session_id \
              AND {})",
            crate::board::ANSWERING_CHECKIN
        )))
        .bind(node)
        .bind(session_id)
        .execute(&state.db)
        .await?;
    }
    Ok(())
}

/// The node that read an event (`matrix@agents` → `agents`), for the stored message's `node`.
fn reader(e: &Event) -> String {
    e.source
        .as_deref()
        .and_then(|s| s.rsplit_once('@').map(|(_, n)| n.to_string()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "fleetlayer".into())
}

async fn cursor(state: &AppState) -> anyhow::Result<Option<String>> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM settings WHERE name = ?").bind(CURSOR).fetch_optional(&state.db).await?;
    Ok(row.map(|r| r.0))
}

async fn set_cursor(state: &AppState, value: i64) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO settings (name, value) VALUES (?, ?) \
         ON CONFLICT (owner_type, owner_id, name) DO UPDATE SET value = excluded.value",
    )
    .bind(CURSOR)
    .bind(value.to_string())
    .execute(&state.db)
    .await?;
    Ok(())
}

/// Channels whose events go straight to the session that owns them, such as a Fleetlayer webhook endpoint's alerts
/// (QUIETDECK_FLEETLAYER_HANDLED_CHANNELS, `talira-alerts=talira infra@agents-talira,ci`). The deck keeps none of their
/// events: it counts them into the triage agent's next wake-up as handled, for the report's archive line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Handled(Vec<(String, Option<String>)>);

impl Handled {
    pub fn from_env(v: Option<&str>) -> Handled {
        Handled(
            v.unwrap_or_default()
                .split(',')
                .filter_map(|item| {
                    let (channel, owner) = match item.split_once('=') {
                        Some((c, o)) => (c.trim(), Some(o.trim()).filter(|o| !o.is_empty())),
                        None => (item.trim(), None),
                    };
                    (!channel.is_empty() && channel != STATUS_CHANNEL)
                        .then(|| (channel.to_string(), owner.map(str::to_string)))
                })
                .collect(),
        )
    }

    fn owner(&self, channel: &str) -> Option<String> {
        self.0.iter().find(|(c, _)| c == channel).map(|(_, o)| o.clone().unwrap_or_else(|| "its owner".into()))
    }

    fn channels(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(c, _)| c.as_str())
    }
}

/// How many room messages one answer had, and how many of them the deck didn't have yet (the rest came first from the
/// node's old reader).
#[derive(Debug, Default, PartialEq)]
pub struct Stored {
    pub read: u32,
    pub new: u32,
    /// Heartbeat messages in the answer.
    pub beats: u32,
    /// Events on the handled channels, per channel with its owner.
    pub handled: Vec<ChannelCount>,
}

/// Stores one answer's room messages, grouped by the node that read them.
async fn store(
    state: &AppState,
    events: &[Event],
    heartbeat: Option<&Heartbeat>,
    handled: &Handled,
) -> anyhow::Result<Stored> {
    let mut by_node: Vec<(String, Vec<IncomingMessage>)> = Vec::new();
    let mut statuses = false;
    let mut beats = 0;
    let mut counts: Vec<ChannelCount> = Vec::new();
    for e in events {
        // A closed pull request, on whichever channel: what waits on it on the Inbox or Work is answered (sc-11153).
        if let Some((pr, happened)) = crate::reports::waits::closed_pr(&e.kind, &e.body)
            && let Err(e) = crate::reports::waits::resolve(state, &pr, happened).await
        {
            tracing::warn!(%pr, error = %e, "answering the entries waiting on a closed pull request");
        }
        if heartbeat.is_some_and(|h| h.channel == e.channel) {
            beats += 1;
            continue;
        }
        if let Some(owner) = handled.owner(&e.channel) {
            match counts.iter_mut().find(|c| c.channel_name == e.channel) {
                Some(c) => c.count += 1,
                None => counts.push(ChannelCount {
                    source: "fleetlayer".into(),
                    channel_name: e.channel.clone(),
                    count: 1,
                    let_through: vec![],
                    handled_by: Some(owner),
                }),
            }
            continue;
        }
        if e.channel == STATUS_CHANNEL {
            apply_status(state, e).await?;
            statuses = true;
            continue;
        }
        let Some(m) = message(e) else { continue };
        let node = reader(e);
        match by_node.iter_mut().find(|(n, _)| *n == node) {
            Some((_, ms)) => ms.push(m),
            None => by_node.push((node, vec![m])),
        }
    }
    if !counts.is_empty() {
        let (state, channels) = (state.clone(), counts.clone());
        tokio::spawn(async move {
            crate::runner::tell_runners(&state, DeckRequest::MessagesArrived { channels }).await;
        });
    }
    let mut stored = Stored { beats, handled: counts, ..Stored::default() };
    for (node, ms) in by_node {
        stored.read += ms.len() as u32;
        for chunk in ms.chunks(quietdeck_types::message::MAX_INGEST) {
            stored.new += crate::messages::ingest(state, &node, chunk.to_vec()).await?.new;
        }
    }
    if statuses {
        state.changed(crate::events::Changed::Sessions);
    }
    Ok(stored)
}

/// One read: waits up to [`WAIT_SECS`] for events after the kept cursor.
pub async fn read_once(
    state: &AppState,
    client: &Client,
    channels: &str,
    heartbeat: Option<&Heartbeat>,
    handled: &Handled,
) -> anyhow::Result<Stored> {
    let after = cursor(state).await?.unwrap_or_else(|| "latest".into());
    let feed = client.events_after(&after, channels, WAIT_SECS).await?;
    let stored = store(state, &feed.events, heartbeat, handled).await?;
    set_cursor(state, feed.next).await?;
    Ok(stored)
}

/// The channels to read: the status channel, the heartbeat's, the rooms and the handled channels.
fn channels(rooms: Option<&str>, heartbeat: Option<&str>, handled: &Handled) -> String {
    let mut all = vec![STATUS_CHANNEL];
    all.extend(heartbeat);
    all.extend(rooms.unwrap_or_default().split(',').map(str::trim).filter(|c| !c.is_empty() && *c != STATUS_CHANNEL));
    for c in handled.channels() {
        if !all.contains(&c) {
            all.push(c);
        }
    }
    all.join(",")
}

/// The channels with the ones carrying GitHub's pull requests (QUIETDECK_FLEETLAYER_PR_CHANNELS, `ci`) added, once
/// each: their events are only read for closed pull requests.
fn with_prs(channels: String, prs: Option<&str>) -> String {
    let mut all: Vec<&str> = channels.split(',').collect();
    for c in prs.unwrap_or_default().split(',').map(str::trim).filter(|c| !c.is_empty()) {
        if !all.contains(&c) {
            all.push(c);
        }
    }
    all.join(",")
}

/// Runs for as long as the deck does, when it has a Fleetlayer address and token.
pub async fn ticker(
    state: AppState,
    rooms: Option<String>,
    prs: Option<String>,
    heartbeat: Option<Heartbeat>,
    handled: Handled,
) {
    let Some(client) = state.fleetlayer.clone() else { return };
    let channels = channels(rooms.as_deref(), heartbeat.as_ref().map(|h| h.channel.as_str()), &handled);
    let channels = with_prs(channels, prs.as_deref());
    tracing::info!(%channels, "reading Fleetlayer's event log");
    let mut failing = false;
    loop {
        // A read waits up to WAIT_SECS for an event; stopping the deck doesn't wait for it.
        let read = tokio::select! {
            r = read_once(&state, &client, &channels, heartbeat.as_ref(), &handled) => r,
            _ = crate::state::until_stopping(state.stopping.clone()) => return,
        };
        let pause = match read {
            Ok(s) => {
                if s.read > 0 {
                    tracing::info!(read = s.read, new = s.new, "room messages from Fleetlayer");
                }
                for c in &s.handled {
                    tracing::info!(channel = %c.channel_name, count = c.count, "events handled by their owner");
                }
                if s.beats > 0
                    && let Some(h) = &heartbeat
                {
                    h.push(&state).await;
                }
                if failing {
                    tracing::info!("reading Fleetlayer's event log again");
                }
                failing = false;
                set_problem(None);
                None
            }
            Err(e) => {
                if !failing {
                    tracing::warn!(error = %e, "can't read Fleetlayer's event log; trying again every minute");
                }
                failing = true;
                set_problem(Some(format!("can't read it: {e}")));
                Some(RETRY)
            }
        };
        if let Some(p) = pause {
            tokio::select! {
                _ = tokio::time::sleep(p) => {}
                _ = crate::state::until_stopping(state.stopping.clone()) => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_that_keeps_failing_is_a_problem_after_five_minutes() {
        set_problem(Some("can't read it: 401".into()));
        let now = crate::db::now_ms();
        assert_eq!(problem(now), None, "not at first");
        set_problem(Some("can't read it: 502".into()));
        let later = problem(now + PROBLEM_AFTER_MS + 1).expect("after five minutes");
        assert!(later.contains("502") && later.contains("for 5 min"), "{later}");
        set_problem(None);
        assert_eq!(problem(now + PROBLEM_AFTER_MS + 1), None, "a read that works clears it");
    }

    fn room_event(id: i64, event_id: &str) -> Event {
        serde_json::from_value(serde_json::json!({
            "id": id, "channel": "infrastructure-alerts", "kind": "matrix.message", "subject": null,
            "summary": "Gatus in Infrastructure alerts: down", "source": "matrix@agents", "at": 1764300000000i64,
            "body": {"room": "Infrastructure alerts", "roomId": "!abc:example.com", "sender": "@gatus:example.com",
                     "eventId": event_id, "text": "pages is down", "link": "https://matrix.to/#/!abc/$e"}
        }))
        .unwrap()
    }

    #[test]
    fn a_room_message_is_stored_as_the_nodes_reader_stored_it() {
        let m = message(&room_event(4, "$e1")).unwrap();
        assert_eq!(
            (m.source.as_str(), m.channel.as_str(), m.channel_name.as_str(), m.external_id.as_str()),
            ("matrix", "!abc:example.com", "Infrastructure alerts", "$e1")
        );
        assert_eq!((m.sender.as_str(), m.body.as_str()), ("@gatus:example.com", "pages is down"));
        assert_eq!(reader(&room_event(4, "$e1")), "agents");
        let other: Event =
            serde_json::from_value(serde_json::json!({"id": 5, "kind": "alertmanager.firing", "at": 0})).unwrap();
        assert!(message(&other).is_none(), "only room messages");
        let mut undecryptable = room_event(6, "$e2");
        undecryptable.kind = "matrix.undecryptable".into();
        assert_eq!(message(&undecryptable).unwrap().external_id, "$e2:undecryptable", "as the node's reader keeps it");
    }

    fn status_event(id: i64, kind: &str, changed_at: &str) -> Event {
        serde_json::from_value(serde_json::json!({
            "id": id, "channel": "session.status", "kind": kind, "subject": "api@laptop", "summary": "",
            "source": "control", "at": 1764300000000i64,
            "body": {"node": "laptop", "sessionId": "s-api", "tab": "api", "cwd": "/home/me/code/api",
                     "status": kind.trim_start_matches("session."), "statusChangedAt": changed_at}
        }))
        .unwrap()
    }

    async fn status_of(state: &AppState) -> (String, i64, i64) {
        sqlx::query_as(
            "SELECT status, status_changed_at, running FROM sessions WHERE node = 'laptop' AND session_id = 's-api'",
        )
        .fetch_one(&state.db)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn status_changes_reach_the_deck_and_an_older_one_doesnt_undo_a_newer() {
        let state = AppState::for_tests().await;
        store(&state, &[status_event(1, "session.working", "2026-11-29T05:00:00Z")], None, &Handled::default())
            .await
            .unwrap();
        let t = |s: &str| s.parse::<jiff::Timestamp>().unwrap().as_millisecond();
        assert_eq!(status_of(&state).await, ("working".into(), t("2026-11-29T05:00:00Z"), 1));
        store(&state, &[status_event(2, "session.idle", "2026-11-29T05:02:00Z")], None, &Handled::default())
            .await
            .unwrap();
        store(&state, &[status_event(3, "session.blocked", "2026-11-29T05:01:00Z")], None, &Handled::default())
            .await
            .unwrap();
        assert_eq!(status_of(&state).await.0, "idle", "the older change is ignored");
        store(&state, &[status_event(4, "session.gone", "2026-11-29T05:03:00Z")], None, &Handled::default())
            .await
            .unwrap();
        assert_eq!(status_of(&state).await.2, 0);
    }

    #[tokio::test]
    async fn working_counts_as_new_work_for_the_overseer() {
        let state = AppState::for_tests().await;
        sqlx::query(
            "INSERT INTO overseer_told (node, session_id, status, status_changed_at, told_at, worked) \
             VALUES ('laptop', 's-api', 'idle', 1, 1, 0)",
        )
        .execute(&state.db)
        .await
        .unwrap();
        store(&state, &[status_event(1, "session.working", "2026-11-29T05:00:00Z")], None, &Handled::default())
            .await
            .unwrap();
        let (worked,): (i64,) = sqlx::query_as("SELECT worked FROM overseer_told").fetch_one(&state.db).await.unwrap();
        assert_eq!(worked, 1);
    }

    #[tokio::test]
    async fn work_ten_minutes_after_a_check_in_is_still_new_work() {
        let state = AppState::for_tests().await;
        let t = |s: &str| s.parse::<jiff::Timestamp>().unwrap().as_millisecond();
        sqlx::query(
            "INSERT INTO overseer_told (node, session_id, status, status_changed_at, told_at, worked) \
             VALUES ('laptop', 's-api', 'idle', 1, 1, 0)",
        )
        .execute(&state.db)
        .await
        .unwrap();
        // A check-in at 04:50, its row never updated, then the person's turn at 05:00: the late window that
        // "started working again" uses mustn't hide this from the worked marking.
        sqlx::query("INSERT INTO board_watch (node, session_id, checkin_at) VALUES ('laptop', 's-api', ?)")
            .bind(t("2026-11-29T04:50:00Z"))
            .execute(&state.db)
            .await
            .unwrap();
        store(&state, &[status_event(1, "session.working", "2026-11-29T05:00:00Z")], None, &Handled::default())
            .await
            .unwrap();
        let (worked,): (i64,) = sqlx::query_as("SELECT worked FROM overseer_told").fetch_one(&state.db).await.unwrap();
        assert_eq!(worked, 1);
        // Within two minutes of the check-in, it's the reply, not new work.
        sqlx::query("UPDATE overseer_told SET worked = 0").execute(&state.db).await.unwrap();
        sqlx::query("UPDATE board_watch SET checkin_at = ?")
            .bind(t("2026-11-29T05:09:00Z"))
            .execute(&state.db)
            .await
            .unwrap();
        store(&state, &[status_event(2, "session.idle", "2026-11-29T05:08:00Z")], None, &Handled::default())
            .await
            .unwrap();
        store(&state, &[status_event(3, "session.working", "2026-11-29T05:10:00Z")], None, &Handled::default())
            .await
            .unwrap();
        let (worked,): (i64,) = sqlx::query_as("SELECT worked FROM overseer_told").fetch_one(&state.db).await.unwrap();
        assert_eq!(worked, 0);
    }

    #[test]
    fn the_status_channel_is_always_read() {
        assert_eq!(channels(None, None, &Handled::default()), "session.status");
        assert_eq!(
            channels(Some("infrastructure-alerts, family,"), None, &Handled::default()),
            "session.status,infrastructure-alerts,family"
        );
        assert_eq!(
            channels(Some("infrastructure-alerts"), Some("alert-heartbeat"), &Handled::default()),
            "session.status,alert-heartbeat,infrastructure-alerts"
        );
    }

    #[test]
    fn the_pull_request_channels_are_read_once_each() {
        assert_eq!(with_prs("session.status".into(), None), "session.status");
        assert_eq!(with_prs("session.status,ci".into(), Some(" ci, github ,")), "session.status,ci,github");
    }

    #[tokio::test]
    async fn a_closed_pull_request_answers_what_waits_on_it() {
        let state = AppState::for_tests().await;
        let set = quietdeck_types::report::ReportSet {
            markdown: "- <Ask id=\"m\" options=\"Done\" pr=\"QuietdeckAI/quietdeck#16\">Done when merged</Ask>\n"
                .into(),
            new: true,
            ..Default::default()
        };
        let me =
            quietdeck_types::action::SessionRef { node: "n1".into(), tab: "email triage".into(), session_id: None };
        let inbox = crate::reports::inbox(&state.db).await.unwrap();
        crate::reports::set(&state, &me, &inbox, set).await.unwrap();
        let pr: Event = serde_json::from_value(serde_json::json!({
            "id": 7, "channel": "ci", "kind": "github.pull_request", "subject": "QuietdeckAI/quietdeck@phone",
            "summary": "PR #16 merged", "source": "endpoint:github", "at": 1764300000000i64,
            "body": {"event": "pull_request", "action": "closed", "repository": "QuietdeckAI/quietdeck", "number": 16,
                     "pr": true, "merged": true}
        }))
        .unwrap();
        let stored = store(&state, &[pr], None, &Handled::default()).await.unwrap();
        assert_eq!(stored, Stored::default(), "nothing kept from it");
        let r = crate::reports::current(&state.db, inbox.id).await.unwrap().unwrap();
        assert_eq!(
            r.answers.iter().map(|a| (a.control.as_str(), a.value.as_str())).collect::<Vec<_>>(),
            [("m", "Done")]
        );
    }

    #[tokio::test]
    async fn a_message_read_twice_is_kept_once_and_the_cursor_is_kept() {
        let state = AppState::for_tests().await;
        assert_eq!(
            store(&state, &[room_event(4, "$e1"), room_event(5, "$e2")], None, &Handled::default()).await.unwrap(),
            Stored { read: 2, new: 2, ..Stored::default() }
        );
        assert_eq!(
            store(&state, &[room_event(5, "$e2")], None, &Handled::default()).await.unwrap(),
            Stored { read: 1, new: 0, ..Stored::default() },
            "the same event from the node's reader"
        );
        assert!(cursor(&state).await.unwrap().is_none());
        set_cursor(&state, 5).await.unwrap();
        assert_eq!(cursor(&state).await.unwrap().as_deref(), Some("5"));
    }

    #[test]
    fn handled_channels_come_from_the_environment_with_the_owner_optional() {
        let h = Handled::from_env(Some(" talira-alerts=talira infra@agents-talira, ci ,session.status,, x= "));
        assert_eq!(h.owner("talira-alerts").as_deref(), Some("talira infra@agents-talira"));
        assert_eq!(h.owner("ci").as_deref(), Some("its owner"));
        assert_eq!(h.owner("x").as_deref(), Some("its owner"));
        assert_eq!(h.owner("session.status"), None, "the status channel is never a handled one");
        assert_eq!(h.owner("infrastructure-alerts"), None);
        assert_eq!(
            channels(Some("infrastructure-alerts,ci"), None, &h),
            "session.status,infrastructure-alerts,ci,talira-alerts,x",
            "read once each"
        );
        assert_eq!(Handled::from_env(None), Handled::default());
    }

    #[tokio::test]
    async fn events_on_a_handled_channel_are_counted_for_their_owner_and_never_stored() {
        let state = AppState::for_tests().await;
        let handled = Handled::from_env(Some("talira-alerts=talira infra@agents-talira"));
        let alert = |id: i64| -> Event {
            serde_json::from_value(serde_json::json!({
                "id": id, "channel": "talira-alerts", "kind": "alertmanager.alert", "subject": "PodCrashLooping",
                "summary": "PodCrashLooping firing", "source": "endpoint:talira-alerts", "at": 1764300000000i64,
                "body": {"status": "firing"}
            }))
            .unwrap()
        };
        let stored = store(&state, &[alert(8), alert(9), room_event(10, "$e4")], None, &handled).await.unwrap();
        assert_eq!((stored.read, stored.new), (1, 1), "only the room message is kept");
        assert_eq!(stored.handled.len(), 1);
        let c = &stored.handled[0];
        assert_eq!((c.source.as_str(), c.channel_name.as_str(), c.count), ("fleetlayer", "talira-alerts", 2));
        assert_eq!(c.handled_by.as_deref(), Some("talira infra@agents-talira"));
        let kept: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM messages").fetch_one(&state.db).await.unwrap();
        assert_eq!(kept.0, 1);
    }

    #[tokio::test]
    async fn a_watchdog_message_is_never_stored_and_pushes_the_runners_health() {
        use std::sync::{Arc, Mutex};
        let state = AppState::for_tests().await;
        let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let seen2 = seen.clone();
        let app = axum::Router::new().route(
            "/external",
            axum::routing::post(move |q: axum::extract::RawQuery, h: axum::http::HeaderMap| async move {
                let auth = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                seen2.lock().unwrap().push((q.0.unwrap_or_default(), auth));
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let url = format!("http://{addr}/external");
        let beat = Heartbeat::from_env(Some("alert-heartbeat"), Some(&url), Some("tok")).unwrap();

        let mut watchdog = room_event(6, "$w1");
        watchdog.channel = "alert-heartbeat".into();
        let stored = store(&state, &[watchdog, room_event(7, "$e3")], Some(&beat), &Handled::default()).await.unwrap();
        assert_eq!(stored, Stored { read: 1, new: 1, beats: 1, ..Stored::default() }, "only the alert is kept");

        // No runner is switched on in this deck, so the heartbeat fails and says why.
        beat.push(&state).await;
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].0.contains("success=false") && seen[0].0.contains("runner"), "{:?}", seen[0]);
        assert_eq!(seen[0].1, "Bearer tok");

        assert!(Heartbeat::from_env(None, Some(&url), Some("tok")).is_none());
        assert!(Heartbeat::from_env(Some("alert-heartbeat"), None, None).unwrap().url.is_none());
    }
}
