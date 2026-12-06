//! Gmail filters for Fleetlayer's gmail-filter leases, against a fake Executor and a fake Fleetlayer CLI, and what
//! the runner tells Fleetlayer as the kind's applier (sc-10267).

use super::*;
use crate::runner::mail::MailState;

const FILTERS: &str = r#"
labels: { path: gm.labels.list, input: { accountId: "${account.executor_account}" } }
gmail_filters:
  create_label: { path: gm.labels.create, input: { accountId: "${account.executor_account}", body: { name: "${lease.label}" } } }
  create: { path: gm.filters.create, input: { accountId: "${account.executor_account}", body: { criteria: { query: "${lease.query}" }, action: { addLabelIds: ["${lease.label_id}"], removeLabelIds: [INBOX, UNREAD] } } } }
  delete: { path: gm.filters.delete, input: { accountId: "${account.executor_account}", id: "${lease.filter_id}" } }
  inbox: { path: gm.threads.list, input: { q: "${lease.query} in:inbox" } }
  move: { path: tools.google.gmail.modify, input: { account: "${account.address}", threadIds: "${thread_ids}", addLabels: ["${lease.label}"], archive: true, read: true } }
"#;

/// A stand-in for the Fleetlayer CLI: `lease list --json` prints `list.json` from its folder; every other call is
/// written to `calls.log`, one per line, and refused when a file `refuse` is there (no applier set for the kind).
fn fake_fleetlayer(dir: &std::path::Path, list: &Value) -> crate::runner::config::FleetlayerLeasesConfig {
    std::fs::write(dir.join("list.json"), list.to_string()).unwrap();
    let script = dir.join("fleetlayer");
    let d = dir.display();
    let body = format!(
        "#!/bin/sh\nif [ \"$2\" = list ]; then cat '{d}/list.json'; exit 0; fi\necho \"$*\" >> '{d}/calls.log'\n\
         if [ -e '{d}/refuse' ]; then echo \"-@agents doesn't apply gmail-filter leases\" >&2; exit 1; fi\n"
    );
    crate::test_scripts::write_script(&script, body).unwrap();
    crate::runner::config::FleetlayerLeasesConfig {
        every: "1m".into(),
        command: script.display().to_string(),
        kind: "gmail-filter".into(),
    }
}

/// What the runner told the fake Fleetlayer, in order.
fn told(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("calls.log")).unwrap_or_default().lines().map(str::to_string).collect()
}

fn runner(url: &str, dir: &std::path::Path) -> Runner {
    let cfg = config(url, FILTERS);
    let tools = ConfiguredTools::new(Some((cfg.executor.clone().unwrap(), "test-token".into())));
    Runner::new(cfg, Arc::new(FakeDeck::default()), Arc::new(tools), Arc::new(FakeAgent::default()), dir.into())
}

fn gmail(fail_create: bool) -> Script {
    Arc::new(move |path: &str, _input: &Value| match path {
        "gm.labels.list" => Ok(json!({"labels": [{"id": "INBOX", "name": "INBOX"}]})),
        "gm.labels.create" => Ok(json!({"id": "Label_7"})),
        "gm.filters.create" if fail_create => Err("Executor error 400: Filter criteria is invalid".into()),
        "gm.filters.create" => Ok(json!({"id": "filter_1"})),
        "gm.threads.list" => Ok(json!({"threads": [{"id": "t1"}, {"id": "t2"}]})),
        "gm.filters.delete" => Err("Executor error 404: Filter not found".into()),
        _ => Ok(json!({})),
    })
}

#[tokio::test]
async fn a_held_lease_gets_a_filter_with_its_label_moves_inbox_mail_and_loses_it_when_released() {
    let (url, calls) = executor(gmail(false)).await;
    let dir = tempfile::tempdir().unwrap();
    let runner = runner(&url, dir.path());
    let held = json!({"kinds": [{"name": "gmail-filter", "held": [{"id": 3, "holder": "api@laptop",
        "payloadKey": "k1", "payload": {"account": "personal", "query": "from:ci.example.com"}}]}]});
    let fl = fake_fleetlayer(dir.path(), &held);
    let mut state = MailState::default();

    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert_eq!(state.lease_filters.len(), 1);
    assert_eq!(state.lease_filters[0].filter_id, "filter_1");
    let log = calls.lock().unwrap().clone();
    let paths: Vec<&str> = log.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        ["gm.labels.list", "gm.labels.create", "gm.filters.create", "gm.threads.list", "tools.google.gmail.modify"]
    );
    assert_eq!(log[1].1["body"]["name"], "Quietdeck/Lease/api");
    assert_eq!(log[2].1["body"]["action"]["addLabelIds"], json!(["Label_7"]));
    assert_eq!(log[2].1["body"]["criteria"]["query"], "from:ci.example.com");
    assert_eq!(log[3].1["q"], "from:ci.example.com in:inbox");
    assert_eq!(log[4].1["threadIds"], json!(["t1", "t2"]));
    // It says which accounts it takes, then that the lease is applied.
    assert_eq!(told(dir.path()), ["lease values gmail-filter account personal --json", "lease applied 3 --json"]);

    // Still held: nothing changes, and nothing is said again.
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert_eq!(calls.lock().unwrap().len(), 5);
    assert_eq!(told(dir.path()).len(), 2);

    // A second holder of the same payload is applied at once: its filter exists.
    let two = json!({"kinds": [{"name": "gmail-filter", "held": [
        {"id": 3, "holder": "api@laptop", "payloadKey": "k1", "appliedAt": "2026-12-06T05:00:00Z",
         "payload": {"account": "personal", "query": "from:ci.example.com"}},
        {"id": 8, "holder": "web@laptop", "payloadKey": "k1",
         "payload": {"account": "personal", "query": "from:ci.example.com"}}]}]});
    std::fs::write(dir.path().join("list.json"), two.to_string()).unwrap();
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert_eq!(calls.lock().unwrap().len(), 5, "no second filter");
    assert_eq!(told(dir.path()).last().unwrap(), "lease applied 8 --json");

    // Released, and the filter was deleted by hand already: removal still counts as done.
    std::fs::write(dir.path().join("list.json"), json!({"kinds": [{"name": "gmail-filter", "held": []}]}).to_string())
        .unwrap();
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert!(state.lease_filters.is_empty());
    assert!(state.lease_reports.told.is_empty(), "ended leases are forgotten");
    assert_eq!(calls.lock().unwrap().last().unwrap().1["id"], "filter_1");
}

#[tokio::test]
async fn a_lease_for_an_account_the_runner_lacks_ends_with_why_and_the_runner_stays_healthy() {
    let (url, calls) = executor(gmail(false)).await;
    let dir = tempfile::tempdir().unwrap();
    let runner = runner(&url, dir.path());
    // 6 Dec 2026: cigen's lease named `work`, and /healthz/runners stayed red until it ended.
    let held = json!({"kinds": [{"name": "gmail-filter", "held": [{"id": 20025, "holder": "cigen@agents",
        "payloadKey": "k1", "payload": {"account": "work", "query": "from:builds@circleci.com"}}]}]});
    let fl = fake_fleetlayer(dir.path(), &held);
    let mut state = MailState::default();

    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert!(calls.lock().unwrap().is_empty(), "nothing asked of Gmail");
    assert!(state.lease_filters.is_empty());
    assert_eq!(
        told(dir.path())[1],
        "lease applied 20025 --failed=the mail filter service has no account work (it has personal) --json"
    );
}

#[tokio::test]
async fn reports_fleetlayer_refuses_are_tried_again_later_until_it_takes_them() {
    let (url, _calls) = executor(gmail(false)).await;
    let dir = tempfile::tempdir().unwrap();
    let runner = runner(&url, dir.path());
    let held = json!({"kinds": [{"name": "gmail-filter", "held": [{"id": 20025, "holder": "cigen@agents",
        "payloadKey": "k1", "payload": {"account": "work", "query": "from:builds@circleci.com"}}]}]});
    let fl = fake_fleetlayer(dir.path(), &held);
    let mut state = MailState::default();

    // Deployed before homeserver names the runner the kind's applier: Fleetlayer refuses, and that's no problem.
    std::fs::write(dir.path().join("refuse"), "").unwrap();
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert_eq!(told(dir.path()), ["lease values gmail-filter account personal --json"], "the rest waits");
    assert_eq!(state.lease_reports.values, None, "refused: not remembered");
    assert!(state.lease_reports.told.is_empty());

    // The applier is set; within the back-off nothing is tried, so the log doesn't fill up.
    std::fs::remove_file(dir.path().join("refuse")).unwrap();
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert_eq!(told(dir.path()).len(), 1);

    // Once it has passed, both reports go and are taken, and are said once.
    state.lease_reports.refused_at = Some(jiff::Timestamp::now() - crate::runner::leases::RETRY);
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap();
    assert_eq!(told(dir.path()).len(), 3);
    assert_eq!(
        told(dir.path())[2],
        "lease applied 20025 --failed=the mail filter service has no account work (it has personal) --json"
    );
    assert_eq!(state.lease_reports.values, Some(vec!["personal".to_string()]));
    assert_eq!(state.lease_reports.refused_at, None);
}

#[tokio::test]
async fn a_filter_gmail_refuses_keeps_its_lease_and_is_the_runners_problem_until_it_works() {
    let (url, calls) = executor(gmail(true)).await;
    let dir = tempfile::tempdir().unwrap();
    let runner = runner(&url, dir.path());
    let held = json!({"kinds": [{"name": "gmail-filter", "held": [{"id": 5, "holder": "api@laptop",
        "payloadKey": "k1", "payload": {"account": "personal", "query": "from:ci.example.com"}}]}]});
    let fl = fake_fleetlayer(dir.path(), &held);
    let mut state = MailState::default();

    let err = crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap_err();
    assert!(err.contains("Filter criteria is invalid"), "{err}");
    // Maybe a passing error: the lease isn't ended, only the accounts were said.
    assert_eq!(told(dir.path()), ["lease values gmail-filter account personal --json"]);

    // The next check tries again.
    let creates = |c: &Arc<StdMutex<Vec<(String, Value)>>>| {
        c.lock().unwrap().iter().filter(|(p, _)| p == "gm.filters.create").count()
    };
    assert_eq!(creates(&calls), 1);
    crate::runner::leases::reconcile(&runner, &fl, &mut state).await.unwrap_err();
    assert_eq!(creates(&calls), 2);
    assert_eq!(told(dir.path()).len(), 1);
}
