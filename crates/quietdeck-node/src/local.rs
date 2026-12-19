//! The node's local socket (mode 0600): one JSON line in, one JSON line out. The CLI and the MCP headers helper ask
//! for a session token here; the menu bar app reads status and usage.
//!
//! A caller claiming to be a Claude Code session is checked: the claimed `CLAUDE_PID` must be an ancestor of the
//! connecting process, and that process's registry entry must carry the claimed session ID. A caller that doesn't
//! pass gets a token for a plain shell on this machine.
//!
//! Codex sets no `CLAUDE_PID`: it runs each command from its app-server with `CODEX_THREAD_ID` set, so the session's
//! terminal isn't an ancestor and the pane variables in the app-server's environment can belong to any tab. A caller
//! claiming a Codex thread gets it when the node's session list has that thread as a running Codex session and a
//! `codex` process is an ancestor of the connecting process. The tab and address come from the list, never the
//! caller. That proves the caller runs under Codex, not under which of its threads: one app-server can serve several.
//!
//! A headless turn of the runner's agent (`claude -p`, see `runner::headless`) has no tab and no registry entry that
//! names one, so the node keeps its own record of the turns running now ([`HeadlessTurns`]): a caller descended from
//! one is that turn, with the agent's tab and the turn's session ID. Only the runner inside this process fills it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use quietdeck_types::directory::SessionInfo;
use quietdeck_types::node::{LocalRequest, LocalResponse, MintedToken, NodeRequest, NodeStatus, TokenSession};
use quietdeck_types::session::AgentKind;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Mutex;

use crate::Node;

/// A cached token is handed out until it has this long left.
const REFRESH_BEFORE: i64 = 5 * 60;

#[derive(Default)]
pub struct TokenCache {
    by_caller: Mutex<HashMap<String, MintedToken>>,
}

/// The headless agent turns running now, by the pid of each turn's `claude` process, and whether any is: the node
/// shows the agent as working while one runs (Nathan, 28 Nov 2026: solo's Inbox said Idle all through a turn).
#[derive(Debug)]
pub struct HeadlessTurns {
    turns: std::sync::Mutex<HashMap<u32, (u64, TokenSession)>>,
    busy: tokio::sync::watch::Sender<bool>,
}

impl Default for HeadlessTurns {
    fn default() -> Self {
        HeadlessTurns { turns: std::sync::Mutex::default(), busy: tokio::sync::watch::channel(false).0 }
    }
}

/// A turn's place in [`HeadlessTurns`], given up when it's dropped: when the child exits, is stopped on a timeout
/// or the turn's future is dropped, so a pid used again later never inherits the identity.
pub struct TurnRegistration {
    turns: Arc<HeadlessTurns>,
    pid: u32,
    seq: u64,
}

impl Drop for TurnRegistration {
    fn drop(&mut self) {
        let mut map = self.turns.turns.lock().expect("headless turns");
        if map.get(&self.pid).is_some_and(|(seq, _)| *seq == self.seq) {
            map.remove(&self.pid);
        }
        let now = !map.is_empty();
        self.turns.busy.send_if_modified(|busy| std::mem::replace(busy, now) != now);
    }
}

impl HeadlessTurns {
    /// Record a turn that has just started, for as long as the returned registration lives.
    pub fn begin(self: &Arc<Self>, pid: u32, tab: String, session_id: String) -> TurnRegistration {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let session = TokenSession { session_id: Some(session_id), tab: Some(tab), address: None };
        self.turns.lock().expect("headless turns").insert(pid, (seq, session));
        self.busy.send_if_modified(|busy| !std::mem::replace(busy, true));
        TurnRegistration { turns: self.clone(), pid, seq }
    }

    /// Whether a turn is running, told each time that changes.
    pub fn busy(&self) -> tokio::sync::watch::Receiver<bool> {
        self.busy.subscribe()
    }

    /// The turns running now.
    #[cfg(test)]
    pub fn running(&self) -> Vec<TokenSession> {
        self.turns.lock().expect("headless turns").values().map(|(_, s)| s.clone()).collect()
    }

    fn get(&self, pid: u32) -> Option<TokenSession> {
        self.turns.lock().expect("headless turns").get(&pid).map(|(_, s)| s.clone())
    }

    /// The running turn `pid` is or descends from, if any.
    pub async fn caller(&self, pid: u32) -> Option<TokenSession> {
        if self.turns.lock().expect("headless turns").is_empty() {
            return None;
        }
        let mut current = pid;
        for _ in 0..64 {
            if let Some(s) = self.get(current) {
                return Some(s);
            }
            match parent_of(current).await {
                Some(p) if p > 1 && p != current => current = p,
                _ => return None,
            }
        }
        None
    }
}

/// Bind the node's socket, unless another node is already answering on it. A second node (a test copy of
/// quietdeck-solo on a machine that runs a node) used to delete the socket and bind its own, so every session's CLI
/// talked to the newcomer until the first node restarted. A leftover file with nothing behind it is replaced.
async fn bind_unless_taken(path: &Path) -> anyhow::Result<UnixListener> {
    if UnixStream::connect(path).await.is_ok() {
        anyhow::bail!(
            "another Quietdeck node is already listening on {}: stop it, or give this one its own socket with QUIETDECK_NODE_SOCKET",
            path.display()
        );
    }
    let _ = std::fs::remove_file(path);
    Ok(UnixListener::bind(path)?)
}

pub async fn serve(node: Arc<Node>, path: &Path) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let listener = bind_unless_taken(path).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    tracing::info!(socket = %path.display(), "local socket listening");
    loop {
        let (stream, _) = listener.accept().await?;
        let node = node.clone();
        tokio::spawn(async move {
            if let Err(e) = handle(node, stream).await {
                tracing::debug!(error = %e, "local socket client");
            }
        });
    }
}

async fn handle(node: Arc<Node>, stream: UnixStream) -> anyhow::Result<()> {
    let peer_pid = stream.peer_cred().ok().and_then(|c| c.pid()).and_then(|p| u32::try_from(p).ok());
    let (r, mut w) = stream.into_split();
    let mut lines = BufReader::new(r).lines();
    while let Some(line) = tokio::time::timeout(Duration::from_secs(30), lines.next_line()).await?? {
        let resp = match serde_json::from_str::<LocalRequest>(&line) {
            Ok(req) => respond(&node, req, peer_pid).await,
            Err(e) => LocalResponse::Err { error: format!("unreadable request: {e}") },
        };
        let mut out = serde_json::to_string(&resp)?;
        out.push('\n');
        w.write_all(out.as_bytes()).await?;
    }
    Ok(())
}

async fn respond(node: &Node, req: LocalRequest, peer_pid: Option<u32>) -> LocalResponse {
    match req {
        LocalRequest::Status => LocalResponse::Status(NodeStatus {
            name: node.config.node.name.clone(),
            deck_url: node.config.deck_url(),
            connected: node.link.is_connected(),
            version: crate::link::version(),
            runner: node.runner.get().is_some(),
        }),
        // Usage readings are Fleetlayer's; kept answering, empty, for older callers.
        LocalRequest::Usage => LocalResponse::Usage { accounts: vec![] },
        LocalRequest::ImportSummaries { .. } => LocalResponse::Err {
            error: "the node's summaries module is gone: Fleetlayer's summaries plugin writes them".into(),
        },
        LocalRequest::Token { session_id, claude_pid, codex_thread_id, address } => {
            let session = match (claude_pid, codex_thread_id) {
                (None, Some(thread)) => verify_codex(node, peer_pid, &thread).await,
                _ => verify_session(node, peer_pid, session_id, claude_pid, address).await,
            };
            match token_for(node, session).await {
                Ok(t) => LocalResponse::Token {
                    token: t.token,
                    deck_url: node.config.deck_url(),
                    expires_at: t.expires_at,
                    caller: t.caller,
                },
                Err(error) => LocalResponse::Err { error },
            }
        }
    }
}

/// The session the caller really is, or None for a plain shell.
async fn verify_session(
    node: &Node,
    peer_pid: Option<u32>,
    session_id: Option<String>,
    claude_pid: Option<u32>,
    address: Option<String>,
) -> Option<TokenSession> {
    if let Some(peer) = peer_pid
        && let Some(turn) = node.headless_turns.caller(peer).await
    {
        return Some(turn);
    }
    let (peer, claude_pid) = (peer_pid?, claude_pid?);
    if !is_ancestor(claude_pid, peer).await {
        tracing::warn!(peer, claude_pid, "a caller claimed a Claude Code process that isn't its ancestor");
        return None;
    }
    let reg = crate::deliver::registration_for_pid(&node.deliverer.claude_sessions_dir, claude_pid).await?;
    if session_id.as_deref().is_some_and(|s| s != reg.session_id) {
        // Claude Code changes the session ID on /clear and resume; the registry is the truth.
        tracing::debug!("caller's CLAUDE_CODE_SESSION_ID differs from the registry; using the registry's");
    }
    let tab = node.sessions.lock().await.iter().find(|s| s.session_id == reg.session_id).and_then(|s| s.tab.clone());
    Some(TokenSession { session_id: Some(reg.session_id), tab, address })
}

/// The Codex session a caller claiming `thread` really is, or None for a plain shell. A headless turn still wins.
async fn verify_codex(node: &Node, peer_pid: Option<u32>, thread: &str) -> Option<TokenSession> {
    let peer = peer_pid?;
    if let Some(turn) = node.headless_turns.caller(peer).await {
        return Some(turn);
    }
    let Some(session) = codex_session(&node.sessions.lock().await, thread) else {
        tracing::debug!(thread, "a caller claimed a Codex thread the node doesn't list as a running Codex session");
        return None;
    };
    if !has_ancestor_named(peer, "codex").await {
        tracing::warn!(peer, thread, "a caller claimed a Codex thread but doesn't run under a codex process");
        return None;
    }
    Some(session)
}

/// The running Codex session with this thread ID, named as the list names it.
fn codex_session(sessions: &[SessionInfo], thread: &str) -> Option<TokenSession> {
    let s = sessions.iter().find(|s| s.session_id == thread && s.agent == AgentKind::Codex && s.running)?;
    Some(TokenSession { session_id: Some(s.session_id.clone()), tab: s.tab.clone(), address: s.address.clone() })
}

async fn token_for(node: &Node, session: Option<TokenSession>) -> Result<MintedToken, String> {
    let key = match &session {
        Some(s) => format!("{}|{}", s.session_id.as_deref().unwrap_or(""), s.tab.as_deref().unwrap_or("")),
        None => "shell".to_string(),
    };
    let now = Timestamp::now().as_second();
    if let Some(t) = node.tokens.by_caller.lock().await.get(&key)
        && t.expires_at.as_second() - now > REFRESH_BEFORE
    {
        return Ok(t.clone());
    }
    let reply = node.link.request(NodeRequest::MintToken { session }, Duration::from_secs(10)).await?;
    let minted: MintedToken = reply.into_result()?;
    node.tokens.by_caller.lock().await.insert(key, minted.clone());
    Ok(minted)
}

/// Whether `ancestor` is `pid` or one of its parents.
pub async fn is_ancestor(ancestor: u32, pid: u32) -> bool {
    let mut current = pid;
    for _ in 0..64 {
        if current == ancestor {
            return true;
        }
        match parent_of(current).await {
            Some(p) if p > 1 && p != current => current = p,
            _ => return false,
        }
    }
    false
}

/// Whether `pid` or one of its parents is a process called `name`.
async fn has_ancestor_named(pid: u32, name: &str) -> bool {
    let mut current = pid;
    for _ in 0..64 {
        if process_name(current).await.as_deref() == Some(name) {
            return true;
        }
        match parent_of(current).await {
            Some(p) if p > 1 && p != current => current = p,
            _ => return false,
        }
    }
    false
}

/// A process's executable name, without its directory.
async fn process_name(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    let name = tokio::fs::read_to_string(format!("/proc/{pid}/comm")).await.ok()?;
    #[cfg(not(target_os = "linux"))]
    let name = {
        let out =
            tokio::process::Command::new("ps").args(["-o", "comm=", "-p", &pid.to_string()]).output().await.ok()?;
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let name = name.trim();
    Some(name.rsplit('/').next().unwrap_or(name).to_string()).filter(|n| !n.is_empty())
}

async fn parent_of(pid: u32) -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        let stat = tokio::fs::read_to_string(format!("/proc/{pid}/stat")).await.ok()?;
        // pid (comm) state ppid ...: comm can hold spaces and parentheses, so read after the last ')'.
        let rest = &stat[stat.rfind(')')? + 1..];
        rest.split_whitespace().nth(1)?.parse().ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let out =
            tokio::process::Command::new("ps").args(["-o", "ppid=", "-p", &pid.to_string()]).output().await.ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn busy_while_any_turn_runs() {
        let turns = Arc::new(HeadlessTurns::default());
        let mut busy = turns.busy();
        assert!(!*busy.borrow());
        let first = turns.begin(1, "t".into(), "s1".into());
        assert!(busy.has_changed().unwrap() && *busy.borrow_and_update());
        let second = turns.begin(2, "t".into(), "s2".into());
        drop(first);
        assert!(!busy.has_changed().unwrap(), "still busy while the second runs");
        drop(second);
        assert!(busy.has_changed().unwrap() && !*busy.borrow_and_update());
    }

    #[tokio::test]
    async fn only_a_running_turn_and_what_it_starts_get_its_identity() {
        let turns = Arc::new(HeadlessTurns::default());
        let me = std::process::id();
        let parent = parent_of(me).await.unwrap();
        let mut child = tokio::process::Command::new("sleep").arg("5").spawn().unwrap();
        let child_pid = child.id().unwrap();

        // Nothing registered: nobody is a turn.
        assert_eq!(turns.caller(child_pid).await, None);

        let reg = turns.begin(me, "email triage".into(), "s-1".into());
        let got = turns.caller(child_pid).await.expect("a process the turn started is the turn");
        assert_eq!(got.tab.as_deref(), Some("email triage"));
        assert_eq!(got.session_id.as_deref(), Some("s-1"));
        assert_eq!(turns.caller(me).await.unwrap().tab.as_deref(), Some("email triage"));
        // A process that doesn't descend from the turn (its parent) gets no tab.
        assert_eq!(turns.caller(parent).await, None);

        drop(reg);
        assert_eq!(turns.caller(child_pid).await, None, "the identity ends with the turn");

        // A later turn on the same pid isn't removed by an earlier registration going away.
        let old = turns.begin(me, "a".into(), "s-old".into());
        let new = turns.begin(me, "b".into(), "s-new".into());
        drop(old);
        assert_eq!(turns.caller(me).await.unwrap().session_id.as_deref(), Some("s-new"));
        drop(new);
        let _ = child.kill().await;
    }

    #[tokio::test]
    async fn this_process_descends_from_its_parent() {
        let me = std::process::id();
        let parent = parent_of(me).await.unwrap();
        assert!(is_ancestor(parent, me).await);
        assert!(is_ancestor(me, me).await);
        assert!(!is_ancestor(me, parent).await);
    }

    #[tokio::test]
    async fn a_second_node_leaves_a_live_socket_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("node.sock");
        let first = bind_unless_taken(&path).await.unwrap();
        let err = bind_unless_taken(&path).await.unwrap_err().to_string();
        assert!(err.contains("already listening"), "{err}");
        drop(first);
        // Nothing answers now: the leftover file is replaced. A process another test is spawning can hold the
        // listener's descriptor between its fork and exec, so the socket may answer for a moment longer.
        let mut tries = 0;
        while let Err(e) = bind_unless_taken(&path).await {
            tries += 1;
            assert!(tries < 50, "{e}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn listed(id: &str, agent: AgentKind, running: bool) -> SessionInfo {
        SessionInfo {
            session_id: id.into(),
            agent,
            workspace: None,
            tab: Some("factgraph".into()),
            address: Some("w1:p3".into()),
            cwd: None,
            status: quietdeck_types::session::AgentStatus::Idle,
            status_changed_at: Timestamp::now(),
            resume_command: None,
            running,
            open_url: None,
            opens_in: None,
        }
    }

    #[test]
    fn a_codex_thread_is_named_only_by_a_running_codex_session() {
        let thread = "01a26768-c5cc-7b63-a396-ced6cd26f82f";
        let got = codex_session(&[listed(thread, AgentKind::Codex, true)], thread).unwrap();
        assert_eq!(got.session_id.as_deref(), Some(thread));
        assert_eq!(got.tab.as_deref(), Some("factgraph"));
        assert_eq!(got.address.as_deref(), Some("w1:p3"), "the address is the list's, not the caller's");
        assert_eq!(codex_session(&[listed(thread, AgentKind::Claude, true)], thread), None);
        assert_eq!(codex_session(&[listed(thread, AgentKind::Codex, false)], thread), None);
        assert_eq!(codex_session(&[listed("other", AgentKind::Codex, true)], thread), None);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn only_a_process_under_codex_runs_under_codex() {
        let d = tempfile::tempdir().unwrap();
        let codex = d.path().join("codex");
        // A link, not a copy: a copy is open for writing until it's closed, and a test forking at that moment
        // keeps it open in the child, so running it fails with "Text file busy". The kernel names the process
        // after the link.
        std::os::unix::fs::symlink("/bin/sh", &codex).unwrap();
        let mut child = tokio::process::Command::new(&codex)
            .args(["-c", "sleep 5 & echo $!; wait"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap()).lines();
        let grandchild: u32 = out.next_line().await.unwrap().unwrap().trim().parse().unwrap();
        assert!(has_ancestor_named(grandchild, "codex").await);
        assert!(!has_ancestor_named(std::process::id(), "codex").await);
        let _ = std::process::Command::new("kill").arg(grandchild.to_string()).status();
        let _ = child.kill().await;
    }
}
