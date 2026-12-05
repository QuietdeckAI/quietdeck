//! The person's own task board, listed on an interval (`runner.due_watch`, sc-9098): the open tasks that are overdue,
//! due within `days` or labelled as a bill go to the deck, which checks each is on the Work document and tells the
//! overseer about any that isn't. Bills sat unseen for two weeks on 4 Dec 2026 because nothing compared the two.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use quietdeck_types::node::DueTask;
use serde_json::{Value, json};

use super::config::DueWatchConfig;

/// The stories in a list tool's answer: an array at the top, or under `body`, `data` or `stories` (one level of
/// each, so Executor's `{status, body: [...]}` and Shortcut's search `{data: [...]}` both read). None when there's no
/// list in it (an error), and None for one page of several (a non-null `next` beside the list, Shortcut's search
/// pages 25 at a time): neither must reach the deck as a whole list, which would drop what it leaves out.
fn stories(listed: &Value) -> Option<&[Value]> {
    fn paged(v: &Value, depth: u8) -> bool {
        let next = v.get("next").is_some_and(|n| !n.is_null() && n.as_str() != Some(""));
        next || (depth > 0 && ["body", "data"].iter().any(|k| v.get(*k).is_some_and(|x| paged(x, depth - 1))))
    }
    if paged(listed, 2) {
        return None;
    }
    fn find(v: &Value, depth: u8) -> Option<&Vec<Value>> {
        if let Some(a) = v.as_array() {
            return Some(a);
        }
        if depth == 0 {
            return None;
        }
        ["body", "data", "stories"].iter().find_map(|k| v.get(*k).and_then(|x| find(x, depth - 1)))
    }
    find(listed, 2).map(Vec::as_slice)
}

/// A deadline as the day it falls on in `tz`: Shortcut's is a timestamp (`2026-12-19T23:00:00Z` is 20 Dec in New
/// Zealand), a plain date stays as it is.
fn deadline_day(v: &Value, tz: &TimeZone) -> Option<Date> {
    let s = v.as_str()?;
    if let Ok(t) = s.parse::<jiff::Timestamp>() {
        return Some(tz.to_datetime(t).date());
    }
    s.get(..10)?.parse().ok()
}

fn label_names(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str().or_else(|| l.get("name").and_then(Value::as_str)))
        .map(str::to_string)
        .collect()
}

/// The tasks that count, from a list tool's answer, on `today` in `tz`: open (not completed or archived), and overdue,
/// due within `w.days`, or carrying one of `w.labels` (case ignored). Soonest first; bills without a deadline last.
/// None when the answer holds no list.
pub fn pick(listed: &Value, w: &DueWatchConfig, today: Date, tz: &TimeZone) -> Option<Vec<DueTask>> {
    let until = today.saturating_add(jiff::Span::new().days(i64::from(w.days)));
    let mut out: Vec<DueTask> = stories(listed)?
        .iter()
        .filter(|s| !s.get("completed").and_then(Value::as_bool).unwrap_or(false))
        .filter(|s| !s.get("archived").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|s| {
            let id = match s.get("id")? {
                Value::Number(n) => format!("sc-{n}"),
                Value::String(id) if id.chars().all(|c| c.is_ascii_digit()) => format!("sc-{id}"),
                Value::String(id) => id.clone(),
                _ => return None,
            };
            let title = s.get("name").or_else(|| s.get("title")).and_then(Value::as_str)?.to_string();
            let deadline = s.get("deadline").and_then(|d| deadline_day(d, tz));
            let labels = label_names(s.get("labels").unwrap_or(&Value::Null));
            let bill = labels.iter().any(|l| w.labels.iter().any(|b| b.eq_ignore_ascii_case(l)));
            let due = deadline.is_some_and(|d| d <= until);
            (due || bill).then(|| DueTask { id, title, deadline: deadline.map(|d| d.to_string()), labels })
        })
        .collect();
    out.sort_by(|a, b| (a.deadline.is_none(), &a.deadline).cmp(&(b.deadline.is_none(), &b.deadline)));
    Some(out)
}

/// The list tool's context: `today` and `until`, for a tool that narrows by date.
pub fn context(w: &DueWatchConfig, today: Date) -> Value {
    let until = today.saturating_add(jiff::Span::new().days(i64::from(w.days)));
    json!({"today": today.to_string(), "until": until.to_string()})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch(labels: &[&str]) -> DueWatchConfig {
        serde_json::from_value(json!({"labels": labels, "list": {"path": "tools.shortcut.stories.queryStories"}}))
            .unwrap()
    }

    #[test]
    fn overdue_due_soon_and_bills_count_and_nothing_done_or_far_off_does() {
        let nz = TimeZone::get("Pacific/Auckland").unwrap();
        let today: Date = "2026-12-07".parse().unwrap();
        let listed = json!({"status": 200, "body": [
            {"id": 8697, "name": "Pay Bay of Islands Electrical", "deadline": "2026-12-19T23:00:00Z", "labels": []},
            {"id": 7000, "name": "Renew the domain", "deadline": "2026-12-01T00:00:00Z", "labels": [{"name": "agent:finances"}]},
            {"id": 8696, "name": "Pay the water bill", "deadline": null, "labels": [{"name": "Bill"}]},
            {"id": 9001, "name": "Book Auckland accommodation", "deadline": "2027-05-20T00:00:00Z", "labels": []},
            {"id": 9002, "name": "Paid already", "deadline": "2026-12-10T00:00:00Z", "completed": true, "labels": []},
            {"id": 9003, "name": "Archived", "deadline": "2026-12-10T00:00:00Z", "archived": true, "labels": []},
            {"id": 9004, "name": "No date, no label", "labels": []}
        ]});
        let got = pick(&listed, &watch(&["bill"]), today, &nz).unwrap();
        let ids: Vec<&str> = got.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["sc-7000", "sc-8697", "sc-8696"], "overdue first, the bill without a date last");
        assert_eq!(got[1].deadline.as_deref(), Some("2026-12-20"), "the day in New Zealand, not UTC's");
        assert_eq!(got[0].labels, ["agent:finances"]);
        assert!(pick(&listed, &watch(&[]), today, &nz).unwrap().iter().all(|t| t.id != "sc-8696"), "no bill labels");
    }

    #[test]
    fn a_list_reads_at_the_top_or_under_data() {
        let utc = TimeZone::UTC;
        let today: Date = "2026-12-05".parse().unwrap();
        let one = json!({"id": "sc-1", "title": "Pay", "deadline": "2026-12-06"});
        assert_eq!(pick(&json!([one.clone()]), &watch(&[]), today, &utc).unwrap().len(), 1);
        assert_eq!(pick(&json!({"data": [one]}), &watch(&[]), today, &utc).unwrap()[0].id, "sc-1");
        assert_eq!(pick(&json!({"error": "nope"}), &watch(&[]), today, &utc), None, "an error isn't an empty list");
        assert_eq!(pick(&json!({"body": []}), &watch(&[]), today, &utc), Some(vec![]), "nothing due is a list");
        let page = json!({"body": {"data": [{"id": 1, "name": "Pay", "deadline": "2026-12-06"}], "next": "/api/v3/search/stories?next=a9"}});
        assert_eq!(pick(&page, &watch(&[]), today, &utc), None, "one page of several isn't the whole list");
        let last = json!({"data": [{"id": 1, "name": "Pay", "deadline": "2026-12-06"}], "next": null});
        assert_eq!(pick(&last, &watch(&[]), today, &utc).unwrap().len(), 1, "the only page is");
        assert_eq!(context(&watch(&[]), today), json!({"today": "2026-12-05", "until": "2026-12-19"}));
    }
}
