//! A batch of claimed cards (sc-11154): simple mail actions run side by side, each card still reports its own
//! results, and forwards and session starts keep their order. Against a stand-in mail backend that takes a fixed time
//! per call, on tokio's paused clock, so the times are exact.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;
use crate::runner::config::ToolSpec;

/// How long each Gmail call of the stand-in takes: about what a `gog` call does.
const CALL: Duration = Duration::from_millis(300);

/// Answers as the fake Executor's `gmail` does, after [`CALL`], counting how many calls run at once.
#[derive(Default)]
struct SlowMail {
    now: AtomicUsize,
    most: AtomicUsize,
    calls: StdMutex<Vec<(String, Value)>>,
}

#[async_trait]
impl Tools for SlowMail {
    async fn call(&self, spec: &ToolSpec, input: Value) -> Result<Value, String> {
        let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(CALL).await;
        self.now.fetch_sub(1, Ordering::SeqCst);
        let path = spec.path.clone().unwrap_or_default();
        self.calls.lock().unwrap().push((path.clone(), input.clone()));
        gmail(&path, &input)
    }
}

struct Batch {
    runner: Runner,
    deck: Arc<FakeDeck>,
    agent: Arc<FakeAgent>,
    mail: Arc<SlowMail>,
    _dir: tempfile::TempDir,
}

fn batch(cards: Vec<Released>, extra_config: &str) -> Batch {
    let cfg = config("http://127.0.0.1:9/mcp", extra_config);
    let deck = Arc::new(FakeDeck::default());
    for r in &cards {
        for a in &r.actions {
            deck.records.lock().unwrap().insert(a.id, a.clone());
        }
    }
    *deck.released.lock().unwrap() = cards;
    *deck.starts.lock().unwrap() = true;
    let agent = Arc::new(FakeAgent::default());
    let mail = Arc::new(SlowMail::default());
    let dir = tempfile::tempdir().unwrap();
    let runner = Runner::new(cfg, deck.clone(), mail.clone(), agent.clone(), dir.path().to_path_buf());
    Batch { runner, deck, agent, mail, _dir: dir }
}

#[tokio::test(start_paused = true)]
async fn ten_archives_run_side_by_side_and_the_one_that_fails_fails_alone() {
    // Ten cards that each archive a thread; the fifth's thread fails to change.
    let thread = |i: i64| if i == 5 { "t_fail".to_string() } else { format!("t{i}") };
    let b = batch((1..=10).map(|i| released(i, json!([archive(&thread(i))]), json!({}))).collect(), "");
    let started = tokio::time::Instant::now();
    let out = b.runner.process().await.unwrap();
    let took = started.elapsed();
    eprintln!("10 archives, {}ms a Gmail call: {}ms", CALL.as_millis(), took.as_millis());
    assert_eq!((out.claimed.len(), out.done, out.failed, out.stopped), (10, 9, 1, 0));
    assert_eq!(b.mail.most.load(Ordering::SeqCst), crate::runner::carry::AT_ONCE);
    // 10 thread reads and 10 changes, 8 at a time: 4 rounds of calls, where one at a time took 20.
    assert_eq!(took, CALL * 4);
    let modified: Vec<Value> =
        b.mail.calls.lock().unwrap().iter().filter(|(p, _)| p.ends_with("modify")).map(|c| c.1.clone()).collect();
    assert_eq!(modified.len(), 10);

    // One report per card, the failure only on its own action.
    let reports = b.deck.reports.lock().unwrap().clone();
    assert_eq!(reports.len(), 10);
    for r in &reports {
        match (&r.result, r.action_id) {
            (ActionResult::Failed { error }, 50) => assert!(error.contains("401"), "{error}"),
            (ActionResult::Done { .. }, id) if id != 50 => {}
            other => panic!("{other:?}"),
        }
    }
    let told: Vec<String> = b.agent.told.lock().unwrap().iter().map(|(_, t)| t.clone()).collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with("Runner: 1 of 10 failed. Archive of 'Subject 5'"), "{}", told[0]);
    assert!(told[0].contains("Card c_5 is waiting with Retry."), "{}", told[0]);
}

#[tokio::test(start_paused = true)]
async fn forwards_and_session_starts_keep_their_order_beside_the_archives() {
    let forward = |tab: &str| {
        json!({"type": "forward", "to": {"node": "laptop", "tab": tab, "session_id": null}, "text": format!("For {tab}"),
            "source": {"account": "personal", "thread_id": "t1"}})
    };
    let mut cards = vec![released(1, start_then_forward(), json!({}))];
    cards.push(released(2, json!([forward("web")]), json!({})));
    cards.extend((3..=8).map(|i| released(i, json!([archive(&format!("t{i}"))]), json!({}))));
    cards.push(released(9, json!([forward("docs"), archive("t9")]), json!({})));
    let b = batch(cards, "eligible: [new_session, forward, archive]\n");
    let out = b.runner.process().await.unwrap();
    assert_eq!((out.done, out.failed), (11, 0), "{:?}", b.deck.reports.lock().unwrap());
    let relayed: Vec<String> = b.deck.relayed.lock().unwrap().iter().map(|(to, _)| to.clone()).collect();
    assert_eq!(relayed, ["api@laptop", "web@laptop", "docs@laptop"]);
    // Card 9 forwards and archives, so it ran in order with the forwards, its archive after its forward.
    let reports = b.deck.reports.lock().unwrap().clone();
    let of_9: Vec<i64> = reports.iter().map(|r| r.action_id).filter(|id| *id / 10 == 9).collect();
    assert_eq!(of_9, [90, 91]);
}

#[tokio::test]
async fn stop_mid_batch_leaves_the_rest_unrun() {
    let h = harness(
        vec![released(1, json!([archive("t1")]), json!({})), released(2, json!([archive("t2")]), json!({}))],
        "",
    )
    .await;
    h.deck.stopped.lock().unwrap().insert(20);
    let out = h.runner.process().await.unwrap();
    assert_eq!((out.done, out.stopped), (1, 1));
    assert_eq!(h.calls_to("tools.google.gmail.modify").len(), 1);
}
