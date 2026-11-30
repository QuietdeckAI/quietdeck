//! What the transcript viewer shares with the summaries module that used to live here (retired, sc-8259; Fleetlayer's
//! summaries plugin writes summaries now): the noise filter, tool-call lines and herdr's auto-continue message.
//! Ported from claude-summarizer's `transcripts.py` (MIT).

use std::sync::{LazyLock, OnceLock};

use jiff::Timestamp;
use regex::Regex;
use serde_json::Value;

pub fn parse_ts(value: Option<&Value>) -> Option<Timestamp> {
    value?.as_str()?.parse::<Timestamp>().ok()
}

/// Python truthiness, for the `a or b or c` fallbacks ported from claude-summarizer.
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn first_truthy<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().filter_map(|k| v.get(*k)).find(|x| truthy(x))
}

pub(crate) const SKIP_ORIGINS: &[&str] = &["task-notification", "plugin", "auto-continuation"];
pub const NOISE_COMMANDS: &[&str] = &[
    "/mcp",
    "/model",
    "/login",
    "/logout",
    "/compact",
    "/clear",
    "/list-agents",
    "/feedback",
    "/effort",
    "/usage",
    "/usage-credits",
    "/autocompact",
    "/config",
    "/status",
    "/cost",
    "/resume",
    "/tui",
    "/reload-plugins",
    "/plugin",
    "/permissions",
    "/doctor",
    "/help",
    "/exit",
    "/fast",
    "/context",
    "/memory",
    "/hooks",
    "/ide",
    "/terminal-setup",
    "/theme",
    "/vim",
    "/statusline",
    "/agents",
    "/rename",
    "/export",
    "/release-notes",
    "/upgrade",
    "/btw",
];
const QUIET_TOOLS: &[&str] =
    &["Read", "Grep", "Glob", "ToolSearch", "TaskOutput", "TodoWrite", "TaskList", "TaskGet", "LSP"];

pub(crate) static SYSTEM_REMINDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<system-reminder>.*?</system-reminder>").unwrap());
pub(crate) static COMMAND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<command-name>(.*?)</command-name>").unwrap());
pub(crate) static COMMAND_ARGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<command-args>(.*?)</command-args>").unwrap());
pub(crate) static PEER_BODY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<(?:cross-session-message|agent-message)[^>]*>(.*?)</(?:cross-session-message|agent-message)>")
        .unwrap()
});

/// herdr's default `[session.auto_continue]` message. `{reason}` is why the session stopped.
pub const HERDR_AUTO_CONTINUE: &str = "Please continue where you left off. ({reason})";
static AUTO_CONTINUE: OnceLock<String> = OnceLock::new();

/// The auto-continue message herdr is configured with, when it isn't the default. Set once, at the node's start.
pub fn set_auto_continue_message(template: &str) {
    let _ = AUTO_CONTINUE.set(template.to_string());
}

/// herdr types its auto-continue message into a session after a restart or a usage limit, the way a person would.
/// It isn't a person's message: it holds nothing worth summarising and doesn't move the catch-up's anchor.
pub fn is_auto_continue(text: &str) -> bool {
    let template = AUTO_CONTINUE.get().map(String::as_str).unwrap_or(HERDR_AUTO_CONTINUE);
    matches_template(template, text.trim())
}

fn matches_template(template: &str, text: &str) -> bool {
    match template.split_once("{reason}") {
        Some((before, after)) => {
            text.len() > before.len() + after.len()
                && text.starts_with(before)
                && text.ends_with(after)
                && !text[before.len()..text.len() - after.len()].contains('\n')
        }
        None => text == template.trim(),
    }
}

/// JSON the way Python's `json.dumps(value, ensure_ascii=False)` writes it (", " and ": " separators), so tool lines
/// match claude-summarizer's.
pub fn python_json(value: &Value) -> String {
    struct PyFormatter;
    impl serde_json::ser::Formatter for PyFormatter {
        fn begin_array_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
            if first { Ok(()) } else { w.write_all(b", ") }
        }
        fn begin_object_key<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
            if first { Ok(()) } else { w.write_all(b", ") }
        }
        fn begin_object_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
            w.write_all(b": ")
        }
    }
    let mut buf = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, PyFormatter);
    serde::Serialize::serialize(value, &mut ser).expect("serialising a Value can't fail");
    String::from_utf8(buf).expect("serde_json writes UTF-8")
}

/// Whitespace collapsed, cut to `n` characters with an ellipsis.
pub fn short(value: &Value, n: usize) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        other => python_json(other),
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= n { text } else { text.chars().take(n - 1).collect::<String>() + "…" }
}

fn arg<'a>(args: &'a Value, keys: &[&str]) -> &'a Value {
    static EMPTY: Value = Value::String(String::new());
    first_truthy(args, keys).unwrap_or(&EMPTY)
}

pub(crate) fn tool_line(name: &str, args: &Value, home: &str) -> Option<String> {
    if QUIET_TOOLS.contains(&name) {
        return None;
    }
    let plain = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        other => python_json(other),
    };
    Some(match name {
        "Bash" => format!("Bash: {}", short(arg(args, &["description", "command"]), 140)),
        "Edit" | "Write" | "NotebookEdit" | "MultiEdit" => {
            let path = plain(arg(args, &["file_path", "notebook_path"]));
            let path = if home.is_empty() { path } else { path.replace(home, "~") };
            format!("{name} {path}")
        }
        "Agent" | "Task" => format!("Agent: {}", short(arg(args, &["description", "prompt"]), 140)),
        "Skill" => {
            let skill = args.get("skill").map(plain).unwrap_or_else(|| "None".into());
            format!("Skill {skill} {}", short(arg(args, &["args"]), 80)).trim().to_owned()
        }
        "SendMessage" => format!(
            "SendMessage to {}: {}",
            args.get("to").map(plain).unwrap_or_else(|| "None".into()),
            short(args.get("message").unwrap_or(&Value::String(String::new())), 120)
        ),
        "WebSearch" | "WebFetch" => format!("{name}: {}", short(arg(args, &["query", "url"]), 120)),
        _ => format!("{name}: {}", short(args, 120)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn short_cuts_with_an_ellipsis() {
        assert_eq!(short(&json!("abcdef"), 4), "abc…");
        assert_eq!(short(&json!("a  b\n c"), 10), "a b c");
        assert_eq!(short(&json!("ééé"), 3), "ééé");
    }

    #[test]
    fn herdrs_auto_continue_prompt_is_recognised() {
        for reason in ["herdr restarted", "the computer restarted", "your usage limit reset"] {
            assert!(is_auto_continue(&format!("Please continue where you left off. ({reason})")), "{reason}");
        }
        assert!(!is_auto_continue("Please continue where you left off. (herdr restarted) And then fix the build."));
        assert!(matches_template("Keep going ({reason}), thanks", "Keep going (herdr restarted), thanks"));
        assert!(!matches_template("Keep going ({reason}), thanks", "Keep going (), thanks"));
        assert!(matches_template("carry on", "carry on"));
        assert!(!matches_template(HERDR_AUTO_CONTINUE, "Please continue where you left off. (a\nb)"));
    }

    #[test]
    fn tool_lines() {
        assert_eq!(tool_line("Read", &json!({"file_path": "/x"}), ""), None, "quiet tools have no line");
        assert_eq!(
            tool_line("Edit", &json!({"file_path": "/Users/sam/code/a.rs"}), "/Users/sam").as_deref(),
            Some("Edit ~/code/a.rs")
        );
        assert_eq!(tool_line("Bash", &json!({"description": "List files"}), "").as_deref(), Some("Bash: List files"));
    }
}
