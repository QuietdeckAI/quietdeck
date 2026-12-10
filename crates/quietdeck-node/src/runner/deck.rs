//! The runner's two counterparts: the deck (over the node's connection) and its agent (on this machine).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use quietdeck_types::card::{ActionRecord, ActionReport, Released};
use quietdeck_types::decision::ReportReceipt;
use quietdeck_types::directory::{SessionStart, SessionStarted};
use quietdeck_types::node::{Delivered, Handoff, NodeRequest};
use quietdeck_types::reading::{HoldVerdict, ItemFacts};
use quietdeck_types::relay::{Delivery, DeliveryKind, DeliveryTarget};

use crate::Node;

const ASK: Duration = Duration::from_secs(30);
/// Starting or resuming a session waits for the orchestrator and the agent to come up.
const START: Duration = Duration::from_secs(160);

#[async_trait]
pub trait DeckApi: Send + Sync {
    async fn take(&self) -> Result<Vec<Released>, String>;
    async fn sort(&self, claims: Vec<i64>, handoffs: Vec<Handoff>) -> Result<Vec<i64>, String>;
    async fn start(&self, action_id: i64) -> Result<ActionRecord, String>;
    async fn report(&self, reports: Vec<ActionReport>) -> Result<Vec<ReportReceipt>, String>;
    async fn relay(&self, to: String, kind: DeliveryKind, body: String) -> Result<Delivered, String>;
    async fn start_session(&self, spec: SessionStart) -> Result<SessionStarted, String>;
    /// An approved close of `tab@node`, through the deck. A deck that can't is refused.
    async fn close_session(&self, _session: String) -> Result<(), String> {
        Err("this deck doesn't close sessions for the runner".into())
    }
    /// An approved compact of `tab@node`, through the deck.
    async fn compact_session(&self, _session: String) -> Result<(), String> {
        Err("this deck doesn't compact sessions for the runner".into())
    }
    async fn resume_session(
        &self,
        node: String,
        session_id: String,
        tab: String,
        cwd: String,
    ) -> Result<SessionStarted, String>;
    /// While the person reads the Inbox: let each new item through now, or hold it? A deck that can't say lets
    /// everything through, as before reading mattered.
    async fn hold_check(&self, items: Vec<ItemFacts>) -> Result<Vec<HoldVerdict>, String> {
        Ok(items.iter().map(|_| HoldVerdict::Let { reason: String::new() }).collect())
    }
    /// What the runner holds now, for the Inbox's "waiting" line.
    async fn held(&self, _summary: Option<String>, _count: u64) -> Result<(), String> {
        Ok(())
    }
    /// Messages seen sent, for the Sent tab.
    async fn mail_sent(&self, _items: Vec<quietdeck_types::mail::MailItem>) -> Result<(), String> {
        Ok(())
    }
    /// Every draft on one account now, for the Drafts tab.
    async fn mail_drafts(&self, _account: String, _drafts: Vec<quietdeck_types::mail::MailItem>) -> Result<(), String> {
        Ok(())
    }
    /// Threads that left the inbox and threads that came back; the deck answers with the cards it resolved.
    async fn threads_left(
        &self,
        _left: Vec<quietdeck_types::mail::LeftThread>,
        _back: Vec<quietdeck_types::mail::LeftThread>,
    ) -> Result<Vec<quietdeck_types::mail::LeftCard>, String> {
        Ok(vec![])
    }
    /// The tasks on the person's board that are overdue, due soon or bills, replacing the deck's list (sc-9098).
    async fn tasks_due(&self, _tasks: Vec<quietdeck_types::node::DueTask>) -> Result<(), String> {
        Ok(())
    }
    /// The runner's health, after each mail check. A deck that doesn't take it is never sent it.
    async fn health(&self, _health: quietdeck_types::node::RunnerHealth) {}
    /// Whether the deck can be reached now. Mail isn't checked until it can: a wake-up the agent acts on needs the
    /// deck (in solo, the node connects a moment after the runner starts).
    fn connected(&self) -> bool {
        true
    }
}

#[async_trait]
pub trait AgentInbox: Send + Sync {
    /// Put a message in front of the agent now, or fail: nothing is queued.
    async fn tell(&self, kind: DeliveryKind, body: String) -> Result<(), String>;
    /// How the agent's last turns went, when the runner runs them itself (headless): (last good turn, last failure
    /// since then with its error). None for an agent in a tab.
    fn turns(&self) -> Option<AgentTurns> {
        None
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentTurns {
    pub ok_at: Option<jiff::Timestamp>,
    pub failed: Option<(jiff::Timestamp, String)>,
}

/// An approved start, as Fleetlayer's plugin start takes it: decided by Fleetlayer as the runner. `notify: off`: the
/// runner never subscribes to events, so a `session.child_done` for it would only be kept, unread (every runner start
/// on 5 Dec said "kept: event.subscribe isn't granted to plugin runner"); the deck learns a session is done from the
/// session itself.
fn start_params(spec: &SessionStart) -> serde_json::Value {
    let harness = match spec.agent {
        quietdeck_types::AgentKind::Claude => "claude",
        quietdeck_types::AgentKind::Codex => "codex",
    };
    serde_json::json!({
        "on": spec.on, "tab": spec.tab, "cwd": spec.cwd, "harness": harness, "prompt": spec.prompt,
        "model": spec.model, "effort": spec.effort, "notify": "off", "why": "an approved action on Quietdeck's deck",
    })
}

/// A resume through Fleetlayer names no tab, so the session comes back in its own. Since Fleetlayer's sc-11233 a
/// resume that keeps the session's tab needs only `start`, while one under another tab needs `read` and `close` on
/// the session as well, which the runner isn't granted: on 10 Dec 2026 a card's resume of tab "emreach" was refused
/// ("plugin:runner@agents-triage-runner may not read …") because it named the card's tab.
fn resume_params(node: &str, session_id: &str, cwd: &str) -> serde_json::Value {
    serde_json::json!({
        "on": node, "resume": session_id, "cwd": cwd, "notify": "off",
        "why": "an approved action on Quietdeck's deck",
    })
}

/// Fleetlayer's answer to a start (`{node, tab, address, sessionId, promptError}`) as the deck's.
fn started(v: serde_json::Value) -> Result<SessionStarted, String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Fl {
        node: String,
        tab: String,
        address: String,
        session_id: Option<String>,
        prompt_error: Option<String>,
    }
    let f: Fl =
        serde_json::from_value(v).map_err(|e| format!("Fleetlayer's start answered something unexpected: {e}"))?;
    Ok(SessionStarted {
        node: f.node,
        tab: f.tab,
        address: f.address,
        session_id: f.session_id,
        prompt_error: f.prompt_error,
    })
}

/// Starts or resumes a session through Fleetlayer's plugin start, so Fleetlayer's policy decides it as
/// `plugin:runner@<node>`, with its start limits and approvals. None when Fleetlayer can't here: no plugin, or a plugin
/// without the `session.start` grant. The deck's path, with its own cap, does it then.
/// A refusal by the policy is final: it isn't tried the other way.
async fn start_via_fleetlayer(
    socket: &std::path::Path,
    params: serde_json::Value,
) -> Option<Result<SessionStarted, String>> {
    use crate::fleetlayer::{SESSION_START, START_ANSWERS_WITHIN};
    let answer =
        crate::fleetlayer::call_within(socket, SESSION_START, params, START_ANSWERS_WITHIN + Duration::from_secs(5))
            .await?;
    match answer {
        Ok(v) => Some(started(v)),
        Err(e) if e.message.contains("isn't granted") || e.message.contains("isn't something the node may call") => {
            tracing::info!(error = %e.message, "Fleetlayer can't start sessions for the runner here; asking the deck");
            None
        }
        Err(e) => Some(Err(e.message)),
    }
}

/// The deck, through this node's connection.
pub struct LinkDeck(pub Arc<Node>);

impl LinkDeck {
    async fn ask<T: serde::de::DeserializeOwned>(&self, req: NodeRequest, timeout: Duration) -> Result<T, String> {
        self.0.link.request(req, timeout).await?.into_result()
    }
}

#[async_trait]
impl DeckApi for LinkDeck {
    async fn take(&self) -> Result<Vec<Released>, String> {
        self.ask(NodeRequest::RunnerTake, ASK).await
    }
    async fn sort(&self, claims: Vec<i64>, handoffs: Vec<Handoff>) -> Result<Vec<i64>, String> {
        self.ask(NodeRequest::RunnerSort { claims, handoffs }, ASK).await
    }
    async fn start(&self, action_id: i64) -> Result<ActionRecord, String> {
        self.ask(NodeRequest::ActionStart { action_id }, ASK).await
    }
    async fn report(&self, reports: Vec<ActionReport>) -> Result<Vec<ReportReceipt>, String> {
        self.ask(NodeRequest::ActionsReport { reports }, ASK).await
    }
    async fn relay(&self, to: String, kind: DeliveryKind, body: String) -> Result<Delivered, String> {
        // Through Fleetlayer where it runs Quietdeck's plugin; the deck's relay otherwise (solo, older machines).
        if let Some(sent) = crate::fleetlayer::send(&crate::fleetlayer::Outgoing::of(&to, &kind, &body, false)).await {
            return sent.map_err(|e| e.to_string());
        }
        self.ask(NodeRequest::Relay { to, kind, body }, ASK).await
    }
    async fn start_session(&self, spec: SessionStart) -> Result<SessionStarted, String> {
        if let Some(started) = start_via_fleetlayer(&crate::fleetlayer::bridge_socket(), start_params(&spec)).await {
            return started;
        }
        self.ask(NodeRequest::StartSession { spec }, START).await
    }
    async fn close_session(&self, session: String) -> Result<(), String> {
        self.ask(NodeRequest::CloseSession { session }, START).await
    }
    async fn compact_session(&self, session: String) -> Result<(), String> {
        self.ask(NodeRequest::CompactSession { session }, START).await
    }
    async fn resume_session(
        &self,
        node: String,
        session_id: String,
        tab: String,
        cwd: String,
    ) -> Result<SessionStarted, String> {
        let params = resume_params(&node, &session_id, &cwd);
        if let Some(started) = start_via_fleetlayer(&crate::fleetlayer::bridge_socket(), params).await {
            return started;
        }
        self.ask(NodeRequest::ResumeSession { node, session_id, tab, cwd }, START).await
    }
    async fn hold_check(&self, items: Vec<ItemFacts>) -> Result<Vec<HoldVerdict>, String> {
        self.ask(NodeRequest::HoldCheck { items }, ASK).await
    }
    async fn held(&self, summary: Option<String>, count: u64) -> Result<(), String> {
        self.ask(NodeRequest::RunnerHeld { summary, count }, ASK).await
    }
    async fn mail_sent(&self, items: Vec<quietdeck_types::mail::MailItem>) -> Result<(), String> {
        self.ask(NodeRequest::MailSent { items }, ASK).await
    }
    async fn mail_drafts(&self, account: String, drafts: Vec<quietdeck_types::mail::MailItem>) -> Result<(), String> {
        self.ask(NodeRequest::MailDrafts { account, drafts }, ASK).await
    }
    async fn threads_left(
        &self,
        left: Vec<quietdeck_types::mail::LeftThread>,
        back: Vec<quietdeck_types::mail::LeftThread>,
    ) -> Result<Vec<quietdeck_types::mail::LeftCard>, String> {
        self.ask(NodeRequest::ThreadsLeftInbox { left, back }, ASK).await
    }
    async fn tasks_due(&self, tasks: Vec<quietdeck_types::node::DueTask>) -> Result<(), String> {
        self.ask(NodeRequest::TasksDue { tasks }, ASK).await
    }
    fn connected(&self) -> bool {
        self.0.link.is_connected()
    }
    async fn health(&self, health: quietdeck_types::node::RunnerHealth) {
        if self.0.link.deck_supports(quietdeck_types::node::FEATURE_RUNNER_HEALTH) {
            self.0.link.push(quietdeck_types::node::NodeFrame::RunnerHealth { health }).await;
        }
    }
}

/// The agent, by its tab on this machine (the node's own delivery: its messaging socket, or the orchestrator), or by
/// `<tab>@<node>` on another node through Fleetlayer.
pub struct LocalAgent {
    pub node: Arc<Node>,
    pub tab: String,
}

#[async_trait]
impl AgentInbox for LocalAgent {
    async fn tell(&self, kind: DeliveryKind, body: String) -> Result<(), String> {
        let session = {
            let sessions = self.node.sessions.lock().await;
            sessions.iter().find(|s| s.running && s.tab.as_deref() == Some(self.tab.as_str())).cloned()
        };
        // An agent on another node (`<tab>@<node>`, a runner on a Unix user of its own) is reached through Fleetlayer.
        // One on this machine gets the runner's words through the node's own delivery (see fleetlayer::carries).
        let remote = self.tab.contains('@');
        if remote || crate::fleetlayer::carries(&kind) {
            let out = crate::fleetlayer::Outgoing::of(&self.tab, &kind, &body, !remote);
            match crate::fleetlayer::send(&out).await {
                Some(sent) => {
                    sent.map_err(|e| e.to_string())?;
                    if let Some(s) = session {
                        self.node.mark_working(&s.session_id).await;
                    }
                    return Ok(());
                }
                None if remote => {
                    return Err(format!(
                        "{} is on another node, and Fleetlayer doesn't run Quietdeck's plugin here",
                        self.tab
                    ));
                }
                None => {}
            }
        }
        let s = session.ok_or_else(|| format!("{} isn't running on this machine", self.tab))?;
        let delivery = Delivery {
            id: format!("r_{}", hex::encode(rand::random::<[u8; 12]>())),
            target: DeliveryTarget {
                tab: self.tab.clone(),
                session_id: Some(s.session_id.clone()),
                address: s.address.clone(),
                agent: s.agent,
            },
            kind,
            body,
        };
        let id = delivery.target.session_id.clone();
        self.node.deliverer.deliver(&delivery).await?;
        if let Some(id) = id {
            self.node.mark_working(&id).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    /// A pretend plugin bridge: answers one call with `answer` and gives back what it was asked.
    fn bridge(
        dir: &std::path::Path,
        answer: serde_json::Value,
    ) -> (std::path::PathBuf, tokio::task::JoinHandle<serde_json::Value>) {
        let socket = dir.join("bridge.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let task = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (r, mut w) = stream.into_split();
            let line = BufReader::new(r).lines().next_line().await.unwrap().unwrap();
            w.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
            serde_json::from_str(&line).unwrap()
        });
        (socket, task)
    }

    fn spec() -> SessionStart {
        serde_json::from_value(serde_json::json!({
            "on": "agents", "tab": "billing", "agent": "claude", "cwd": "~/code/billing", "prompt": "Look at sc-1."
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn an_approved_start_goes_to_fleetlayer_as_the_runner() {
        let d = tempfile::tempdir().unwrap();
        let (socket, asked) = bridge(
            d.path(),
            serde_json::json!({"result": {
                "node": "agents", "tab": "billing", "address": "billing@agents", "sessionId": "s1", "promptError": null
            }}),
        );
        let s = start_via_fleetlayer(&socket, start_params(&spec())).await.unwrap().unwrap();
        assert_eq!((s.node.as_str(), s.session_id.as_deref()), ("agents", Some("s1")));
        let call = asked.await.unwrap();
        assert_eq!(call["rpc"], "_fleetlayer.dev/session/start");
        assert_eq!(call["params"]["on"], "agents");
        assert_eq!(call["params"]["prompt"], "Look at sc-1.");
        assert_eq!(call["params"]["notify"], "off");
    }

    #[tokio::test]
    async fn a_refusal_is_final_but_a_missing_grant_falls_back_to_the_deck() {
        let d = tempfile::tempdir().unwrap();
        let (socket, _) = bridge(
            d.path(),
            serde_json::json!({"error": "starts_per_day reached for plugin:runner@agents", "code": -32011}),
        );
        let refused = start_via_fleetlayer(&socket, start_params(&spec())).await.unwrap();
        assert!(refused.unwrap_err().contains("starts_per_day"));

        let d = tempfile::tempdir().unwrap();
        let (socket, _) = bridge(
            d.path(),
            serde_json::json!({"error": "session.start isn't granted to plugin runner in node.yaml", "code": -32011}),
        );
        assert!(start_via_fleetlayer(&socket, start_params(&spec())).await.is_none());

        let d = tempfile::tempdir().unwrap();
        assert!(start_via_fleetlayer(&d.path().join("none.sock"), start_params(&spec())).await.is_none(), "no plugin");
    }

    #[test]
    fn a_resume_names_the_session() {
        let p = resume_params("laptop", "s9", "~/code/api");
        assert_eq!((p["on"].as_str(), p["resume"].as_str()), (Some("laptop"), Some("s9")));
        assert!(p.get("tab").is_none(), "the session keeps its own tab: another needs read and close on it");
        assert_eq!(p["notify"], "off", "the runner reads no child_done events");
    }
}
