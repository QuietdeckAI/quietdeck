//! Webhooks, retired (sc-8207): Fleetlayer's endpoints receive them now (`fleetlayer endpoint`) and deliver each event
//! to the session that owns it. What's left is the kind the deck's old endpoints read, for timeline rows they wrote,
//! and the sentence the retired routes and command answer with.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What the retired `/api/hooks` routes (410 Gone) and `quietdeck hooks` say.
pub const HOOKS_RETIRED: &str = "webhooks moved to Fleetlayer: `fleetlayer-control endpoint add --label <label> \
    --channel <channel>` makes an endpoint, and `fleetlayer endpoints` lists them";

/// How the deck reads what arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HookKind {
    /// Any JSON (or text): a title is taken from the usual fields. Lenient, for Gatus, which doesn't escape its JSON.
    Generic,
    /// Alertmanager's `webhook_configs` format: one event per alert, firing and resolved.
    Alertmanager,
}

impl HookKind {
    pub fn as_str(self) -> &'static str {
        match self {
            HookKind::Generic => "generic",
            HookKind::Alertmanager => "alertmanager",
        }
    }
    pub fn parse(s: &str) -> Option<HookKind> {
        match s {
            "generic" => Some(HookKind::Generic),
            "alertmanager" => Some(HookKind::Alertmanager),
            _ => None,
        }
    }
}
