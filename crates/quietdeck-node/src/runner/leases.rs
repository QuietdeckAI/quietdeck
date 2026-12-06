//! Gmail filters for Fleetlayer's gmail-filter leases (`gmail_filters.fleetlayer`): every interval the runner lists
//! the held leases and makes its filters match their payloads ([`reconcile`]), creating each filter (with the
//! holder's label, out of the inbox and unread, matching inbox mail moved under it) and deleting the ones no held
//! lease covers. Leases themselves are Fleetlayer's (its leases plugin); the deck has none.
//!
//! The runner is the kind's applier (sc-10267): it tells Fleetlayer which accounts it takes (`lease values`), so a
//! lease naming another is refused before anyone approves it, and whether it made each held lease's filter (`lease
//! applied`). A lease for an account it doesn't have ends with the reason, and its holder is told: it asks for the
//! impossible, which is the holder's problem, not the runner's health. A filter Gmail refuses stays the runner's
//! problem and is tried again next check (the error may pass), with the lease held. A Fleetlayer with no applier set
//! for the kind (or an older one) refuses the reports: that's logged, and they're tried again every [`RETRY`].

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Runner;
use super::config::{FleetlayerLeasesConfig, GmailFiltersConfig};
use super::mail::MailState;
use super::tools;

/// Make the filter (with its label, out of the inbox and unread) and move matching inbox mail under it: the filter's
/// ID, the label's ID and how many threads moved.
async fn create_filter(
    r: &Runner,
    cfg: &GmailFiltersConfig,
    acct: &Value,
    id: &Value,
    query: &str,
    label: &str,
) -> Result<(String, String, usize), String> {
    let label_id = label_id(r, cfg, acct, label).await?;
    let ctx = json!({"account": acct, "lease": {"id": id, "query": query, "label": label, "label_id": label_id}});
    let made = r.tools.call(&cfg.create, tools::render(&cfg.create.input, &ctx)?).await?;
    let filter_id = made
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("creating the filter returned no id: {}", tools::short(&made)))?
        .to_string();
    let moved = match (&cfg.inbox, &cfg.move_threads) {
        (Some(inbox), Some(mv)) => {
            let found = r.tools.call(inbox, tools::render(&inbox.input, &ctx)?).await?;
            let ids: Vec<Value> = found
                .get("threads")
                .and_then(Value::as_array)
                .map(|t| t.iter().filter_map(|t| t.get("id").cloned()).collect())
                .unwrap_or_default();
            if !ids.is_empty() {
                let mut ctx = ctx.clone();
                ctx["thread_ids"] = Value::Array(ids.clone());
                r.tools.call(mv, tools::render(&mv.input, &ctx)?).await?;
            }
            ids.len()
        }
        _ => 0,
    };
    Ok((filter_id, label_id, moved))
}

async fn delete_filter(
    r: &Runner,
    cfg: &GmailFiltersConfig,
    acct: &Value,
    id: &Value,
    query: &str,
    label: &str,
    filter_id: &str,
) -> Result<Value, String> {
    let ctx = json!({"account": acct, "lease": {"id": id, "query": query, "label": label, "filter_id": filter_id}});
    match r.tools.call(&cfg.delete, tools::render(&cfg.delete.input, &ctx)?).await {
        Ok(_) => Ok(json!({"removed": true})),
        // Deleted by hand already: the step's goal holds.
        Err(e) if e.contains("404") || e.to_lowercase().contains("not found") => {
            Ok(json!({"removed": true, "already_gone": true}))
        }
        Err(e) => Err(e),
    }
}

/// A Gmail filter the runner made for a Fleetlayer lease's payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeaseFilter {
    pub account: String,
    pub query: String,
    /// The payload's key in Fleetlayer (`payloadKey`).
    pub key: String,
    pub filter_id: String,
    pub label: String,
}

/// A payload some held lease asks for, with its first holder (`<tab>@<node>`), and the leases that ask for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub account: String,
    pub query: String,
    pub key: String,
    pub holder: String,
    /// Every held lease asking for this payload.
    pub ids: Vec<u64>,
    /// Those not yet reported applied (no `appliedAt`).
    pub unapplied: Vec<u64>,
}

/// How long after Fleetlayer refuses a report the runner tries its reports again.
pub const RETRY: jiff::SignedDuration = jiff::SignedDuration::from_mins(10);

/// What Fleetlayer has accepted from the runner as the kind's applier, so each is said once: kept in memory only, so
/// a restarted runner says it again.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Reports {
    /// The accounts last accepted for the `account` field.
    pub values: Option<Vec<String>>,
    /// Leases whose report (applied or not) Fleetlayer accepted.
    pub told: std::collections::BTreeSet<u64>,
    /// When Fleetlayer last refused a report: none is tried again until [`RETRY`] has passed.
    pub refused_at: Option<jiff::Timestamp>,
}

impl Reports {
    /// Whether to try reports now: none refused, or the last refusal is [`RETRY`] old.
    fn due(&self) -> bool {
        self.refused_at.is_none_or(|at| jiff::Timestamp::now().duration_since(at) >= RETRY)
    }
}

/// The payloads the held leases of `kind` ask for, once each, from `fleetlayer lease list --json`
/// (`{kinds: [{name, held: [lease]}], unlisted: [lease]}`: a held lease of a kind since removed from the settings is
/// in `unlisted` until it ends), in the order Fleetlayer lists them. None when the answer doesn't know the kind at all:
/// then nothing changes, rather than every filter going at once.
pub fn held(list: &Value, kind: &str) -> Option<Vec<Held>> {
    let mut out: Vec<Held> = vec![];
    let listed: Vec<&Value> =
        list["kinds"].as_array().into_iter().flatten().filter(|k| k["name"].as_str() == Some(kind)).collect();
    let unlisted: Vec<Value> = list["unlisted"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["kind"].as_str() == Some(kind))
        .cloned()
        .collect();
    if listed.is_empty() && unlisted.is_empty() {
        return None;
    }
    let leases = listed.into_iter().flat_map(|k| k["held"].as_array().cloned().unwrap_or_default()).chain(unlisted);
    for l in leases {
        let (Some(account), Some(query)) = (l["payload"]["account"].as_str(), l["payload"]["query"].as_str()) else {
            continue;
        };
        let id = l["id"].as_u64();
        let unapplied = id.filter(|_| l["appliedAt"].is_null());
        if let Some(h) = out.iter_mut().find(|h| h.account == account && h.query == query) {
            h.ids.extend(id);
            h.unapplied.extend(unapplied);
            continue;
        }
        out.push(Held {
            account: account.to_string(),
            query: query.to_string(),
            key: l["payloadKey"].as_str().unwrap_or_default().to_string(),
            holder: l["holder"].as_str().unwrap_or("-").to_string(),
            ids: id.into_iter().collect(),
            unapplied: unapplied.into_iter().collect(),
        });
    }
    Some(out)
}

/// What to make and what to take away so the filters match the held payloads exactly.
pub fn plan<'a>(held: &'a [Held], made: &'a [LeaseFilter]) -> (Vec<&'a Held>, Vec<&'a LeaseFilter>) {
    let missing = held.iter().filter(|h| !made.iter().any(|m| m.account == h.account && m.query == h.query)).collect();
    let stale = made.iter().filter(|m| !held.iter().any(|h| h.account == m.account && h.query == m.query)).collect();
    (missing, stale)
}

/// The label a held lease's filter puts on what it catches: its first holder's tab.
pub fn holder_label(holder: &str) -> String {
    let tab = holder.rsplit_once('@').map_or(holder, |(tab, _)| tab);
    let tab = if tab.is_empty() || tab == "-" { "script" } else { tab };
    format!("Quietdeck/Lease/{tab}")
}

/// List the held leases and make the filters match: create what's missing, remove what no held lease covers. Each
/// change is kept in `lease_filters` as it happens, so a failure part-way leaves it true. The runner's own problems,
/// if any, together; a lease it can't apply only ends, with the reason.
pub async fn reconcile(r: &Runner, fl: &FleetlayerLeasesConfig, state: &mut MailState) -> Result<(), String> {
    let (made, told) = (&mut state.lease_filters, &mut state.lease_reports);
    let cfg = r.cfg.gmail_filters.as_ref().ok_or("runner.gmail_filters isn't set in node.yaml")?;
    // A BTreeMap: in order, so only a real change is said again.
    let accounts: Vec<String> = r.cfg.accounts.keys().cloned().collect();
    if told.values.as_ref() != Some(&accounts) && told.due() {
        let mut args = vec!["values".to_string(), fl.kind.clone(), "account".to_string()];
        args.extend(accounts.iter().cloned());
        if report(fl, told, &args).await {
            told.values = Some(accounts.clone());
        }
    }
    let list = fleetlayer(fl, &["list"]).await?;
    let list: Value = serde_json::from_slice(&list).map_err(|e| format!("{} lease list --json: {e}", fl.command))?;
    let held = held(&list, &fl.kind)
        .ok_or_else(|| format!("Fleetlayer's leases list no {} kind: the filters stay as they are", fl.kind))?;
    // Forget what was said about leases that have ended.
    told.told.retain(|id| held.iter().any(|h| h.ids.contains(id)));
    let (missing, stale) = plan(&held, made);
    let (missing, stale): (Vec<Held>, Vec<LeaseFilter>) =
        (missing.into_iter().cloned().collect(), stale.into_iter().cloned().collect());
    let mut problems = vec![];
    for h in missing {
        let Some(acct) = r.account_ctx(&h.account) else {
            let why = format!("the mail filter service has no account {} (it has {})", h.account, accounts.join(", "));
            applied(fl, told, &h.ids, Some(&why)).await;
            continue;
        };
        let label = holder_label(&h.holder);
        match create_filter(r, cfg, &acct, &Value::from(h.key.clone()), &h.query, &label).await {
            Ok((filter_id, _, moved)) => {
                tracing::info!(account = %h.account, query = %h.query, holder = %h.holder, moved, "lease filter made");
                made.push(LeaseFilter { account: h.account, query: h.query, key: h.key, filter_id, label });
            }
            // Maybe a passing error (a 5xx, a rate limit, a token to refresh): the lease stays held, and the next
            // check tries again.
            Err(e) => problems.push(format!("making the filter for {} ({}): {e}", h.query, h.account)),
        }
    }
    // Every held lease whose filter exists now and that Fleetlayer doesn't know is applied.
    for h in &held {
        if made.iter().any(|m| m.account == h.account && m.query == h.query) {
            applied(fl, told, &h.unapplied, None).await;
        }
    }
    for m in stale {
        let Some(acct) = r.account_ctx(&m.account) else {
            problems.push(format!("account {} isn't in the runner's config any more", m.account));
            continue;
        };
        match delete_filter(r, cfg, &acct, &Value::from(m.key.clone()), &m.query, &m.label, &m.filter_id).await {
            Ok(_) => {
                tracing::info!(account = %m.account, query = %m.query, "lease filter removed");
                made.retain(|f| f != &m);
            }
            Err(e) => problems.push(format!("removing the filter for {} ({}): {e}", m.query, m.account)),
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("; ")) }
}

/// Tell Fleetlayer whether these leases were applied (`why`: they couldn't be), once each it accepts.
async fn applied(fl: &FleetlayerLeasesConfig, told: &mut Reports, ids: &[u64], why: Option<&str>) {
    for id in ids {
        if told.told.contains(id) || !told.due() {
            continue;
        }
        let mut args = vec!["applied".to_string(), id.to_string()];
        if let Some(why) = why {
            tracing::warn!(lease = id, "lease not applied: {why}");
            args.push(format!("--failed={}", why.chars().take(300).collect::<String>()));
        }
        if report(fl, told, &args).await {
            told.told.insert(*id);
        }
    }
}

/// A report to Fleetlayer as the kind's applier: whether it was accepted. It's refused when no applier is set for
/// the kind or the Fleetlayer is older: that's logged and tried again after [`RETRY`], never the runner's health.
async fn report(fl: &FleetlayerLeasesConfig, told: &mut Reports, args: &[String]) -> bool {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match fleetlayer(fl, &args).await {
        Ok(_) => {
            tracing::debug!(args = ?args, "runner: told Fleetlayer about its leases");
            told.refused_at = None;
            true
        }
        Err(e) => {
            tracing::info!(error = %e, "runner: Fleetlayer didn't take the lease report; trying again in 10 minutes");
            told.refused_at = Some(jiff::Timestamp::now());
            false
        }
    }
}

/// `fleetlayer lease <args> --json`, within 30 seconds: what it printed.
async fn fleetlayer(fl: &FleetlayerLeasesConfig, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = tokio::process::Command::new(&fl.command);
    cmd.arg("lease").args(args).arg("--json").kill_on_drop(true);
    let what = format!("{} lease {}", fl.command, args.first().copied().unwrap_or_default());
    let out = tokio::time::timeout(std::time::Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| format!("{what} took over 30 seconds"))?
        .map_err(|e| format!("running {}: {e}", fl.command))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{what} failed: {}", err.trim()));
    }
    Ok(out.stdout)
}

/// The lease label's ID, made first when it doesn't exist.
async fn label_id(r: &Runner, cfg: &GmailFiltersConfig, acct: &Value, label: &str) -> Result<String, String> {
    let list = r.cfg.labels.as_ref().ok_or("runner.labels isn't set, so the runner can't find the lease's label")?;
    let ctx = json!({"account": acct, "lease": {"label": label}});
    let found = r.tools.call(list, tools::render(&list.input, &ctx)?).await?;
    let existing = found.get("labels").and_then(Value::as_array).and_then(|ls| {
        ls.iter()
            .find(|l| l.get("name").and_then(Value::as_str) == Some(label))
            .and_then(|l| l.get("id"))
            .and_then(Value::as_str)
    });
    if let Some(id) = existing {
        return Ok(id.to_string());
    }
    let made = r.tools.call(&cfg.create_label, tools::render(&cfg.create_label.input, &ctx)?).await?;
    made.get("id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("creating label {label} returned no id: {}", tools::short(&made)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_follow_the_held_payloads() {
        let list = json!({"kinds": [
            {"name": "build-server", "held": [{"id": 1, "holder": "a@x", "payload": null}]},
            {"name": "gmail-filter", "held": [
                {"id": 2, "holder": "ci watch@agents", "payloadKey": "k1",
                 "payload": {"account": "docspring", "query": "from:builds@circleci.com"}},
                {"id": 3, "holder": "other@agents", "payloadKey": "k1",
                 "payload": {"account": "docspring", "query": "from:builds@circleci.com"}},
                {"id": 4, "holder": "-@agents", "payloadKey": "k2",
                 "payload": {"account": "personal", "query": "from:x@y.com"}}
            ], "asking": [{"id": 5, "holder": "z@agents", "payload": {"account": "a", "query": "from:q"}}]}
        ], "ended": []});
        let held = held(&list, "gmail-filter").unwrap();
        assert_eq!(held.len(), 2, "one per payload, held leases only");
        assert_eq!(super::held(&json!({"kinds": [], "ended": []}), "gmail-filter"), None, "unknown kind: no change");
        let removed = json!({"kinds": [], "unlisted": [
            {"kind": "gmail-filter", "holder": "a@b", "payload": {"account": "x", "query": "from:y"}}
        ]});
        assert_eq!(super::held(&removed, "gmail-filter").unwrap().len(), 1, "a removed kind's held lease counts");
        assert_eq!(held[0].holder, "ci watch@agents");
        assert_eq!(holder_label(&held[0].holder), "Quietdeck/Lease/ci watch");
        assert_eq!(holder_label(&held[1].holder), "Quietdeck/Lease/script");
        let made = vec![
            LeaseFilter {
                account: "docspring".into(),
                query: "from:builds@circleci.com".into(),
                key: "k1".into(),
                filter_id: "f1".into(),
                label: "Quietdeck/Lease/ci watch".into(),
            },
            LeaseFilter {
                account: "docspring".into(),
                query: "from:gone@x.com".into(),
                key: "k9".into(),
                filter_id: "f9".into(),
                label: "Quietdeck/Lease/old".into(),
            },
        ];
        let (missing, stale) = plan(&held, &made);
        assert_eq!(missing.iter().map(|h| h.key.as_str()).collect::<Vec<_>>(), vec!["k2"]);
        assert_eq!(stale.iter().map(|m| m.filter_id.as_str()).collect::<Vec<_>>(), vec!["f9"]);
    }
}
