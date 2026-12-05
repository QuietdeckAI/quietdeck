//! Pings on the phone app (sc-9545). Adapted from Fleetlayer's crates/fleetlayer-control/src/push.rs (Apache-2.0, same
//! owner).
//!
//! The phone registers with a push relay (Fleetlayer's `fleetlayer-push`, which holds the Apple and Google keys) and
//! gives the deck three things with `PUT /phones/push`: the relay's address, its handle there, and an age post-quantum
//! recipient (`age1pq1…`) whose identity never leaves the phone. Each ping is sealed to that recipient here, so the
//! relay, Apple and Google see only that something arrived for the phone; the phone opens it and shows the text.
//!
//! - **The handle is the one secret kept in clear.** It can do nothing but send that one phone sealed pushes, the phone
//!   can drop it, and the relay rate-limits it.
//! - **Only relays deck.yaml allows** (`push_relays`; [`DEFAULT_RELAY`] when left out): a phone can't make the deck
//!   call any other address.
//! - A handle the relay says is gone is forgotten; a phone signed out loses its row with its sign-in, and one unused
//!   for 30 days (whose sign-in has ended, though it's deleted only when next used) loses it before the next ping.

use std::sync::OnceLock;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use base64::Engine;
use garde::Validate;
use quietdeck_types::api::{PhonePush, PhonePushOffer, PhonePushState};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::auth::Owner;
use crate::db::{Db, now_ms};
use crate::error::{AppError, AppResult};
use crate::passkeys::IDLE_MS;
use crate::state::AppState;

/// The relay the Quietdeck app in the App Store registers with (Fleetlayer's, which serves Quietdeck's bundle ID too).
pub const DEFAULT_RELAY: &str = "https://push.fleetlayer.ai";
/// The most bytes a push's plaintext takes, so the sealed push stays within the relay's limit (and Apple's 4096 bytes).
pub const MAX_PLAINTEXT: usize = 900;

/// A ping, as a phone shows it.
pub struct Note {
    pub title: String,
    pub body: String,
    /// What a tap opens, for the app: `{"ping": id}`.
    pub open: Value,
    /// Pushes with the same thread replace each other on the phone. Hashed: the relay sees it.
    pub thread: Option<String>,
}

fn clip(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n { s } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

/// An opaque, stable value from `s`, for the relay's collapse ID.
fn hex8(s: &str) -> String {
    Sha256::digest(s.as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The push's plaintext, at most [`MAX_PLAINTEXT`] bytes: the body is shortened until it fits. The same shape as
/// Fleetlayer's (`v`, `kind`, `title`, `body`, `open`, `at`), so one Notification Service Extension opens both.
pub fn plaintext(n: &Note, at_ms: i64) -> Vec<u8> {
    let title = clip(&n.title, 80);
    let mut body = clip(&n.body, 300);
    loop {
        let v = json!({"v": 1, "kind": "ping", "title": title, "body": body, "open": n.open, "at": at_ms});
        let bytes = serde_json::to_vec(&v).unwrap_or_default();
        if bytes.len() <= MAX_PLAINTEXT || body.is_empty() {
            return bytes;
        }
        let keep = body.chars().count().saturating_sub(40);
        body = if keep == 0 { String::new() } else { clip(&body, keep) };
    }
}

/// `plaintext` sealed to the phone's recipient, as the relay takes it (base64).
pub fn seal(recipient: &str, plaintext: &[u8]) -> anyhow::Result<String> {
    let to: age::pq::Recipient = recipient.parse().map_err(|e| anyhow::anyhow!("not an age1pq recipient: {e}"))?;
    let sealed = age::encrypt(&to, plaintext)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(sealed))
}

fn http() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(10)).build().unwrap_or_default())
}

/// What the relay said.
#[derive(Debug, PartialEq)]
enum Sent {
    Yes,
    Gone,
    No(String),
}

async fn post(relay: &str, handle: &str, sealed: String, collapse: Option<&str>) -> Sent {
    let mut body = json!({"handle": handle, "sealed": sealed, "urgent": true});
    if let Some(c) = collapse {
        body["collapse"] = json!(c);
    }
    match http().post(format!("{relay}/v1/push")).json(&body).send().await {
        Ok(r) if r.status().is_success() => Sent::Yes,
        Ok(r) if r.status() == reqwest::StatusCode::GONE => Sent::Gone,
        Ok(r) => {
            let status = r.status();
            let text = r.text().await.unwrap_or_default();
            let message =
                serde_json::from_str::<Value>(&text).ok().and_then(|v| v["message"].as_str().map(str::to_string));
            Sent::No(format!("{status} {}", message.unwrap_or_default()).trim().to_string())
        }
        Err(e) => Sent::No(e.to_string()),
    }
}

/// How a ping went to the phones.
#[derive(Debug, Default, PartialEq)]
pub struct Pushed {
    pub phones: usize,
    pub delivered: usize,
}

/// Seal `note` to every phone with push on and send it through its relay, to all phones at once. Relays deck.yaml no
/// longer lists are skipped; a handle the relay says is gone is forgotten, and so is a phone whose sign-in has gone
/// unused past [`IDLE_MS`].
pub async fn send_all(db: &Db, relays: &[String], note: &Note) -> anyhow::Result<Pushed> {
    let now = now_ms();
    sqlx::query(
        "DELETE FROM phone_push WHERE token_hash IN \
         (SELECT token_hash FROM auth_sessions WHERE ? - last_seen_at > ?)",
    )
    .bind(now)
    .bind(IDLE_MS)
    .execute(db)
    .await?;
    let rows: Vec<(String, String, String, String)> =
        sqlx::query_as("SELECT token_hash, relay, handle, recipient FROM phone_push ORDER BY created_at")
            .fetch_all(db)
            .await?;
    let text = plaintext(note, now);
    let collapse = note.thread.as_deref().map(|t| format!("p{}", hex8(t)));
    let phones = rows.len();
    let sends = rows.into_iter().filter_map(|(token_hash, relay, handle, recipient)| {
        if !relays.contains(&relay) {
            tracing::warn!(%relay, "a phone's push relay isn't in deck.yaml's push_relays any more: not sent");
            return None;
        }
        let sealed = seal(&recipient, &text).map_err(|e| tracing::warn!("sealing a push: {e}")).ok()?;
        let collapse = collapse.clone();
        Some(async move { (token_hash, post(&relay, &handle, sealed, collapse.as_deref()).await) })
    });
    let mut out = Pushed { phones, delivered: 0 };
    for (token_hash, sent) in futures::future::join_all(sends).await {
        match sent {
            Sent::Yes => out.delivered += 1,
            Sent::Gone => {
                tracing::info!("the push relay forgot a phone's handle: push is off for it until it registers again");
                sqlx::query("DELETE FROM phone_push WHERE token_hash = ?").bind(&token_hash).execute(db).await?;
            }
            Sent::No(why) => tracing::warn!("a push to a phone wasn't delivered: {why}"),
        }
    }
    Ok(out)
}

/// This phone takes pushes from now on (or with a new handle or key). Checked: a relay deck.yaml allows, and a
/// recipient age can seal to.
pub async fn register(db: &Db, relays: &[String], token_hash: &str, p: &PhonePush) -> Result<(), String> {
    let relay = p.relay.trim_end_matches('/').to_string();
    if !relays.contains(&relay) {
        return Err(format!("{relay} isn't a push relay this deck uses (deck.yaml's push_relays)"));
    }
    if p.recipient.parse::<age::pq::Recipient>().is_err() {
        return Err("recipient is an age post-quantum recipient (age1pq1…)".into());
    }
    sqlx::query(
        "INSERT INTO phone_push (token_hash, relay, handle, recipient, created_at) VALUES (?, ?, ?, ?, ?) \
         ON CONFLICT (token_hash) DO UPDATE SET relay = excluded.relay, handle = excluded.handle, \
         recipient = excluded.recipient",
    )
    .bind(token_hash)
    .bind(&relay)
    .bind(&p.handle)
    .bind(&p.recipient)
    .bind(now_ms())
    .execute(db)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// No more pushes on this phone.
pub async fn unregister(db: &Db, token_hash: &str) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM phone_push WHERE token_hash = ?").bind(token_hash).execute(db).await?;
    Ok(())
}

/// The phone's own sign-in, which its push registration hangs on: only the phone app registers itself.
fn this_phone(owner: &Owner) -> AppResult<&str> {
    match (&owner.phone, &owner.session_hash) {
        (Some(_), Some(hash)) => Ok(hash),
        _ => Err(AppError::Forbidden("only the phone app registers itself for pushes".into())),
    }
}

/// `GET /phones/push`: where this phone may register, and whether it has.
pub async fn offer(State(state): State<AppState>, owner: Owner) -> AppResult<Json<PhonePushOffer>> {
    let hash = this_phone(&owner)?;
    let on = sqlx::query("SELECT 1 FROM phone_push WHERE token_hash = ?").bind(hash).fetch_optional(&state.db).await?;
    Ok(Json(PhonePushOffer { relays: state.config.push_relays(), on: on.is_some() }))
}

/// `PUT /phones/push`: this phone takes pings as pushes, sealed to its key, through its relay.
pub async fn set_push(
    State(state): State<AppState>,
    owner: Owner,
    Json(p): Json<PhonePush>,
) -> AppResult<Json<PhonePushState>> {
    p.validate().map_err(|e| AppError::BadRequest(e.to_string()))?;
    let hash = this_phone(&owner)?;
    register(&state.db, &state.config.push_relays(), hash, &p).await.map_err(AppError::BadRequest)?;
    tracing::info!(phone = owner.phone.as_deref().unwrap_or(""), "a phone takes pushes");
    Ok(Json(PhonePushState { push: true }))
}

/// `DELETE /phones/push`: no more pushes on this phone.
pub async fn drop_push(State(state): State<AppState>, owner: Owner) -> AppResult<Json<PhonePushState>> {
    let hash = this_phone(&owner)?;
    unregister(&state.db, hash).await?;
    Ok(Json(PhonePushState { push: false }))
}

#[cfg(test)]
mod tests;
