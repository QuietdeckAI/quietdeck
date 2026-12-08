//! Carrying out a batch of claimed cards (sc-11154). After Approve All, a batch is mostly archives, and the runner
//! used to do them one at a time, each a thread read for the freshness check and then a change: 30 of them took about
//! a minute, and the person watching Gmail thought it had broken.
//!
//! - The freshness checks' thread reads go up to [`AT_ONCE`] at a time before sorting.
//! - A card whose released actions are all simple mail actions (archive, mark read, label, not spam) runs alongside up
//!   to [`AT_ONCE`] - 1 others like it; its own actions keep their order. Every other card (forwards, session starts,
//!   drafts, stories) runs one at a time in the batch's order, as before, beside them.
//! - Each card still starts each action with the deck and reports its own results, so Stop, a failure, Retry and a
//!   hand-off behave as they did.
//!
//! Gmail's `batchModify` (`gog gmail batch modify`) isn't used: it takes message IDs, not threads, so it would miss a
//! message that reached the thread after the check and change what an archive means; and it fails or succeeds as a
//! whole, so one bad thread couldn't fail alone. gog's thread commands that take several IDs (`gmail archive
//! --thread`, `gmail labels modify`) call Gmail once per thread in turn, so they're no faster than calls side by side.

use std::collections::HashMap;

use futures::future::BoxFuture;
use futures::{FutureExt, StreamExt};
use quietdeck_types::Action;
use quietdeck_types::action::SessionRef;
use quietdeck_types::card::{ActionReport, ActionResult, Released};

use super::{Runner, ThreadMeta, Threads, describe, released_actions, thread_of};

/// How many Gmail calls (thread reads, simple cards) run at once.
pub(super) const AT_ONCE: usize = 8;

/// What one card's run did.
#[derive(Default)]
pub(super) struct CardRun {
    pub done: usize,
    pub failed: usize,
    pub stopped: usize,
    pub attempted: usize,
    /// Each failure, for the agent whose card it was.
    pub failures: Vec<(SessionRef, String)>,
}

/// A card that only changes labels on threads, so it can run beside others like it.
fn simple(r: &Released) -> bool {
    let actions = released_actions(r);
    !actions.is_empty()
        && actions.iter().all(|a| {
            matches!(
                a.action,
                Action::Archive { .. } | Action::MarkRead { .. } | Action::NotSpam { .. } | Action::Label { .. }
            )
        })
}

impl Runner {
    /// Reads every thread the batch's actions name, [`AT_ONCE`] at a time, so sorting finds them read. Answers the
    /// threads it couldn't read, with why, so sorting hands their cards over with that error without reading again.
    pub(super) async fn read_threads(
        &self,
        taken: &[Released],
        threads: &mut Threads,
    ) -> HashMap<(String, String), String> {
        let mut wanted: Vec<(String, String)> = vec![];
        for r in taken {
            for rec in released_actions(r) {
                if let Some((account, thread)) = thread_of(&rec.action) {
                    let key = (account.to_string(), thread.to_string());
                    if !threads.contains_key(&key) && !wanted.contains(&key) {
                        wanted.push(key);
                    }
                }
            }
        }
        let mut unread = HashMap::new();
        if self.cfg.thread.is_none() || wanted.len() < 2 {
            return unread;
        }
        // Boxed, so the futures are Send for any lifetime: a closure's future inside a stream isn't, to rustc.
        let reads: Vec<BoxFuture<'_, _>> = wanted
            .into_iter()
            .map(|(account, thread)| {
                async move {
                    let meta = self.thread_meta(&account, &thread).await;
                    ((account, thread), meta)
                }
                .boxed()
            })
            .collect();
        let read = futures::stream::iter(reads).buffer_unordered(AT_ONCE).collect::<Vec<_>>().await;
        for (key, meta) in read {
            match meta {
                Ok(m) => {
                    threads.insert(key, m);
                }
                Err(e) => {
                    unread.insert(key, e);
                }
            }
        }
        unread
    }

    /// Runs the claimed cards: the simple ones side by side, the rest in order. Results come back in the batch's
    /// order.
    pub(super) async fn carry_out(
        &self,
        claimed: &[&Released],
        threads: &HashMap<(String, String), ThreadMeta>,
    ) -> Vec<CardRun> {
        let (side_by_side, in_order): (Vec<_>, Vec<_>) =
            claimed.iter().copied().enumerate().partition(|(_, r)| simple(r));
        let ordered = async {
            let mut runs = vec![];
            for (i, r) in in_order {
                runs.push((i, self.run_card(r, threads).await));
            }
            runs
        };
        let runs: Vec<BoxFuture<'_, _>> = side_by_side
            .into_iter()
            .map(|(i, r)| async move { (i, self.run_card(r, threads).await) }.boxed())
            .collect();
        let together = futures::stream::iter(runs).buffer_unordered(AT_ONCE).collect::<Vec<_>>();
        let (mut runs, more) = tokio::join!(ordered, together);
        runs.extend(more);
        runs.sort_by_key(|(i, _)| *i);
        runs.into_iter().map(|(_, run)| run).collect()
    }

    /// One card's released actions, in order, each started with the deck first; then one report of their results.
    async fn run_card(&self, r: &Released, threads: &HashMap<(String, String), ThreadMeta>) -> CardRun {
        let mut run = CardRun::default();
        let mut reports = Vec::new();
        // Sessions this card started or resumed, by (node, tab): a forward to one waits for it.
        let mut opened: HashMap<(String, String), Result<(), String>> = HashMap::new();
        for rec in released_actions(r) {
            let started = match self.deck.start(rec.id).await {
                Ok(s) => s,
                Err(e) => {
                    // Stopped, or no longer ours: don't run it.
                    tracing::info!(action = rec.id, error = %e, "the deck refused to start an action");
                    run.stopped += 1;
                    continue;
                }
            };
            run.attempted += 1;
            let result = if started.action != rec.action || started.card_version != rec.card_version {
                Err("the action's payload changed after it was released: not run".to_string())
            } else {
                self.run_in_card(r, &rec.action, threads, &mut opened).await
            };
            match result {
                Ok(outcome) => {
                    run.done += 1;
                    reports.push(ActionReport {
                        action_id: rec.id,
                        result: ActionResult::Done { outcome: Some(outcome) },
                    });
                }
                Err(error) => {
                    run.failed += 1;
                    run.failures.push((
                        r.card.posted_by.clone(),
                        format!(
                            "{} of '{}' ({}): {error}. Card c_{} is waiting with Retry.",
                            describe(&rec.action),
                            r.card.input.subject,
                            self.cfg.account_label(&r.card.input.account),
                            r.card.id
                        ),
                    ));
                    reports.push(ActionReport { action_id: rec.id, result: ActionResult::Failed { error } });
                }
            }
        }
        if !reports.is_empty()
            && let Err(e) = self.deck.report(reports).await
        {
            tracing::warn!(error = %e, card = r.card.id, "reporting results to the deck");
        }
        run
    }
}
