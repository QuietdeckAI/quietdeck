//! Passkey sign-in for the owner's browsers (webauthn-rs, used unmodified). Nothing a browser can reach works without
//! it, except the sign-in screen itself.
//!
//! - The first passkey, and recovery when every passkey is lost, take a one-time setup code from the deck's
//!   container (`quietdeck-server setup-code`): access to the container is what proves it's the owner.
//! - Signed in, Settings adds a passkey per device.
//! - A sign-in makes a browser session: a random token in an HttpOnly, SameSite=Strict cookie, stored hashed, good
//!   while it's used at least once every 30 days.
//! - The phone app signs in through a signed-in browser (sc-9230): the deck's `/phone` page asks for a one-time code
//!   (`/auth/phone/code`) for the app to swap for a token of its own (`/auth/phone/token`), sent as `Authorization:
//!   Bearer qdp_…`: a session like a browser's, 30 days, keeping that browser's passkey or Fleetlayer sign-in.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use aide::axum::ApiRouter;
use aide::axum::routing::{delete, get, patch, post};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE, USER_AGENT};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use quietdeck_types::api::{
    AuthState, Ceremony, CeremonyFinish, PasskeyInfo, PasskeyRename, PhoneCode, PhoneCodeQuery, PhoneInfo, PhoneToken,
    PhoneTokenRequest, RegisterStart,
};
use sha2::{Digest, Sha256};
use webauthn_rs::prelude::{
    Passkey, PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential, Url, Uuid,
    Webauthn, WebauthnBuilder,
};

use crate::auth::{Owner, normalise_code, random_bytes, sha256_hex};
use crate::db::{Db, now_ms, ts, ts_opt};
use crate::error::{AppError, AppResult, bad};
use crate::state::AppState;
use crate::{openapi::Id, phone_push};

pub const COOKIE_NAME: &str = "qd_auth";
/// A browser session ends after this long unused.
pub(crate) const IDLE_MS: i64 = 30 * 24 * 3600 * 1000;
/// `last_seen_at` is written at most this often.
const TOUCH_MS: i64 = 3600 * 1000;
const CEREMONY_TTL: Duration = Duration::from_secs(300);
pub const SETUP_CODE_TTL_MS: i64 = 15 * 60 * 1000;

pub fn webauthn(public_url: &str) -> anyhow::Result<Webauthn> {
    let origin = Url::parse(public_url).map_err(|e| anyhow::anyhow!("QUIETDECK_PUBLIC_URL {public_url:?}: {e}"))?;
    let rp_id = origin
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("QUIETDECK_PUBLIC_URL {public_url:?} has no host"))?
        .to_string();
    if rp_id.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok() {
        anyhow::bail!(
            "QUIETDECK_PUBLIC_URL {public_url:?} is an IP address, and passkeys need a domain name: use the name you \
             open the deck at (http://localhost:<port> works on the deck's own machine)"
        );
    }
    let built = WebauthnBuilder::new(&rp_id, &origin).and_then(|b| b.rp_name("Quietdeck").build());
    built.map_err(|e| anyhow::anyhow!("passkeys for QUIETDECK_PUBLIC_URL {public_url:?}: {e}"))
}

enum Pending {
    Register {
        state: PasskeyRegistration,
        device_name: String,
        setup_code_hash: Option<String>,
    },
    SignIn {
        state: PasskeyAuthentication,
    },
    /// A phone app's one-time code (the ceremony's ID), from the browser session with this token hash.
    Phone {
        session_hash: String,
        /// PKCE (S256): the swap must bring the verifier that hashes to this.
        challenge: Option<String>,
    },
}

/// Ceremonies in progress, for five minutes each. Memory is enough: a restart only means trying again.
#[derive(Default)]
pub struct Ceremonies(Mutex<HashMap<String, (Instant, Pending)>>);

impl Ceremonies {
    fn put(&self, pending: Pending) -> String {
        let id = B64.encode(random_bytes::<16>());
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, (at, _)| at.elapsed() < CEREMONY_TTL);
        map.insert(id.clone(), (Instant::now(), pending));
        id
    }

    fn take(&self, id: &str) -> Result<Pending, AppError> {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match map.remove(id) {
            Some((at, p)) if at.elapsed() < CEREMONY_TTL => Ok(p),
            _ => Err(AppError::BadRequest("that sign-in attempt expired: start again".into())),
        }
    }
}

/// Sign-in routes, without the `/api` prefix (`crate::openapi` mounts them with the rest of the API).
pub fn router() -> ApiRouter<AppState> {
    ApiRouter::new()
        .api_route("/auth/state", get(auth_state))
        .api_route("/auth/register/start", post(register_start))
        .api_route("/auth/register/finish", post(register_finish))
        .api_route("/auth/login/start", post(login_start))
        .api_route("/auth/login/finish", post(login_finish))
        .api_route("/auth/logout", post(logout))
        .api_route("/passkeys", get(list))
        .api_route("/passkeys/{id}", patch(rename).delete(remove))
        .api_route("/auth/phone/code", post(phone_code))
        .api_route("/auth/phone/token", post(phone_token))
        .api_route("/phones", get(phones))
        .api_route("/phones/{id}", delete(remove_phone))
        .api_route("/phones/push", get(phone_push::offer).put(phone_push::set_push).delete(phone_push::drop_push))
}

/// The cookie's value, when the request has one.
fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers.get_all(COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|pair| {
        let (name, value) = pair.trim().split_once('=')?;
        (name == COOKIE_NAME && !value.is_empty()).then(|| value.to_string())
    })
}

/// The phone app's token, when the request has one: `Authorization: Bearer qdp_…`.
pub fn phone_token_of(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ")?.trim();
    token.starts_with(PHONE_TOKEN_PREFIX).then(|| token.to_string())
}

pub const PHONE_TOKEN_PREFIX: &str = "qdp_";

/// A signed-in browser or phone: its passkey, or none for a session from Fleetlayer's sign-in service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    pub passkey_id: Option<i64>,
    /// How the Caller is described: `<device> (passkey <id>)`, `<handle> (Fleetlayer sign-in)`, or for a phone
    /// `<phone> (phone app)`.
    pub device: String,
    /// The person's ID at Fleetlayer's sign-in (`sub`), for a session from it.
    pub person: Option<String>,
    /// The phone's name, for the phone app's session (a bearer token, not a cookie).
    pub phone: Option<String>,
    /// The session's token hash.
    pub session_hash: String,
}

/// A session's row: last seen, its passkey and that passkey's name, or the sign-in's person and handle; the phone's
/// name.
type SessionRow = (i64, Option<i64>, Option<String>, Option<String>, Option<String>, Option<String>);

/// Whether this deck signs in with passkeys: not when it signs in through Fleetlayer's sign-in service. The passkeys
/// stay stored, and come back if the deck stops using the sign-in service.
pub fn passkeys_on(state: &AppState) -> bool {
    state.signin.is_none()
}

/// The signed-in owner, if the request's cookie, or the phone app's bearer token, is a live session. With
/// Fleetlayer's sign-in, only its sessions count: a browser signed in with a passkey before signs in again through
/// Fleetlayer. A request with a phone's token is the phone's, whatever cookie it carries; a phone's token never works
/// as a cookie, nor a browser's as a phone's.
pub async fn owner_from_cookie(state: &AppState, parts: &Parts) -> Result<Option<SignedIn>, AppError> {
    let db = &state.db;
    let (token, phone) = match phone_token_of(&parts.headers) {
        Some(token) => (token, true),
        None => match cookie_token(&parts.headers) {
            Some(token) => (token, false),
            None => return Ok(None),
        },
    };
    let hash = sha256_hex(&token);
    let now = now_ms();
    // A passkey session ends with its passkey (ON DELETE CASCADE); a sign-in session has none.
    let row: Option<SessionRow> = sqlx::query_as(
        "SELECT s.last_seen_at, p.id, p.device_name, s.signin_sub, s.signin_handle, s.phone FROM auth_sessions s \
         LEFT JOIN passkeys p ON p.id = s.passkey_id WHERE s.token_hash = ? \
         AND ((p.id IS NOT NULL AND ?) OR s.signin_sub IS NOT NULL) AND (s.phone IS NOT NULL) = ?",
    )
    .bind(&hash)
    .bind(passkeys_on(state))
    .bind(phone)
    .fetch_optional(db)
    .await?;
    let Some((last_seen, passkey_id, device_name, signin_sub, signin_handle, phone_name)) = row else {
        return Ok(None);
    };
    let device = match (&phone_name, passkey_id) {
        (Some(name), _) => format!("{name} (phone app)"),
        (None, Some(id)) => format!("{} (passkey {id})", device_name.as_deref().unwrap_or("passkey")),
        (None, None) => format!(
            "{} (Fleetlayer sign-in)",
            signin_handle.or(signin_sub.clone()).unwrap_or_else(|| "the owner".into())
        ),
    };
    let signed_in = SignedIn {
        passkey_id,
        device,
        person: if passkey_id.is_some() { None } else { signin_sub },
        phone: phone_name,
        session_hash: hash.clone(),
    };
    if now - last_seen > IDLE_MS {
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?").bind(&hash).execute(db).await?;
        return Ok(None);
    }
    if now - last_seen > TOUCH_MS {
        sqlx::query("UPDATE auth_sessions SET last_seen_at = ? WHERE token_hash = ?")
            .bind(now)
            .bind(&hash)
            .execute(db)
            .await?;
    }
    Ok(Some(signed_in))
}

fn secure(state: &AppState) -> bool {
    state.public_url.starts_with("https://")
}

pub(crate) fn set_cookie(state: &AppState, token: &str) -> HeaderValue {
    // 400 days is the longest browsers keep a cookie; the session itself ends after 30 days unused.
    let attrs = if secure(state) { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=34560000{attrs}"))
        .expect("the cookie is ASCII")
}

fn clear_cookie(state: &AppState) -> HeaderValue {
    let attrs = if secure(state) { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{attrs}"))
        .expect("the cookie is ASCII")
}

/// The WebAuthn user handle: one owner per deck, so one handle, derived from the deck's own key.
fn user_handle(state: &AppState) -> Uuid {
    let digest = Sha256::new().chain_update(state.signing_key.as_slice()).chain_update(b"webauthn-user").finalize();
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    Uuid::from_bytes(b)
}

async fn load_passkeys(db: &Db) -> anyhow::Result<Vec<(i64, Passkey)>> {
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, passkey FROM passkeys ORDER BY id").fetch_all(db).await?;
    rows.into_iter().map(|(id, json)| Ok((id, serde_json::from_str(&json)?))).collect()
}

fn credential_id(p: &Passkey) -> String {
    B64.encode::<&[u8]>(p.cred_id().as_ref())
}

async fn auth_state(State(state): State<AppState>, parts: Parts) -> AppResult<Json<AuthState>> {
    let signed_in = owner_from_cookie(&state, &parts).await?.is_some() || state.dev_trust_local;
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM passkeys").fetch_one(&state.db).await?;
    let signin = state.signin.is_some();
    // With Fleetlayer's sign-in, no passkey is needed to get in, so no setup code is asked for first.
    Ok(Json(AuthState { signed_in, setup_needed: count.0 == 0 && !signin, signin }))
}

async fn setup_code_valid(db: &Db, code: &str) -> Result<String, AppError> {
    let hash = sha256_hex(&normalise_code(code));
    let ok: Option<(i64,)> = sqlx::query_as(
        "SELECT 1 FROM enrolment_codes WHERE code_hash = ? AND purpose = 'passkey' AND used_at IS NULL \
         AND expires_at > ?",
    )
    .bind(&hash)
    .bind(now_ms())
    .fetch_optional(db)
    .await?;
    match ok {
        Some(_) => Ok(hash),
        None => Err(AppError::Unauthorized(
            "that setup code is unknown, used or expired: run `quietdeck-server setup-code` in the deck's container"
                .into(),
        )),
    }
}

async fn register_start(
    State(state): State<AppState>,
    parts: Parts,
    Json(req): Json<RegisterStart>,
) -> AppResult<Json<Ceremony>> {
    garde::Validate::validate(&req).map_err(bad)?;
    passkeys_allowed(&state)?;
    // Signed in adds a device; otherwise only a setup code will do.
    let setup_code_hash = match &req.setup_code {
        Some(code) => Some(setup_code_valid(&state.db, code).await?),
        None => {
            match owner_from_cookie(&state, &parts).await? {
                None => {
                    return Err(AppError::Unauthorized(
                        "sign in first, or use a setup code from `quietdeck-server setup-code`".into(),
                    ));
                }
                Some(s) if s.phone.is_some() => {
                    return Err(AppError::Forbidden("add a passkey in a browser, not from the phone app".into()));
                }
                Some(_) => {}
            }
            None
        }
    };
    let existing = load_passkeys(&state.db).await?;
    let exclude = existing.iter().map(|(_, p)| p.cred_id().clone()).collect::<Vec<_>>();
    let (options, reg) = state
        .webauthn
        .start_passkey_registration(user_handle(&state), "owner", "Quietdeck owner", Some(exclude))
        .map_err(|e| AppError::Internal(anyhow::anyhow!("starting passkey registration: {e}")))?;
    let ceremony =
        state.ceremonies.put(Pending::Register { state: reg, device_name: req.device_name, setup_code_hash });
    Ok(Json(Ceremony { ceremony, options: serde_json::to_value(options).map_err(anyhow::Error::from)? }))
}

async fn register_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CeremonyFinish>,
) -> AppResult<Response> {
    let Pending::Register { state: reg, device_name, setup_code_hash } = state.ceremonies.take(&req.ceremony)? else {
        return Err(AppError::BadRequest("that isn't a registration".into()));
    };
    let credential: RegisterPublicKeyCredential =
        serde_json::from_value(req.credential).map_err(|e| AppError::BadRequest(format!("the credential: {e}")))?;
    let passkey = state
        .webauthn
        .finish_passkey_registration(&credential, &reg)
        .map_err(|e| AppError::Unauthorized(format!("the passkey didn't verify: {e}")))?;
    let now = now_ms();
    let mut tx = crate::db::write_tx(&state.db).await?;
    if let Some(hash) = setup_code_hash {
        let used = sqlx::query(
            "UPDATE enrolment_codes SET used_at = ? WHERE code_hash = ? AND purpose = 'passkey' AND used_at IS NULL \
             AND expires_at > ?",
        )
        .bind(now)
        .bind(&hash)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if used.rows_affected() != 1 {
            return Err(AppError::Unauthorized("that setup code was used or expired meanwhile".into()));
        }
    }
    let id = sqlx::query(
        "INSERT INTO passkeys (user_id, credential_id, passkey, device_name, created_at, last_used_at) \
         VALUES (1, ?, ?, ?, ?, ?)",
    )
    .bind(credential_id(&passkey))
    .bind(serde_json::to_string(&passkey).map_err(anyhow::Error::from)?)
    .bind(&device_name)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    tx.commit().await?;
    tracing::info!(passkey = %device_name, "passkey registered");
    sign_in(&state, &headers, id).await
}

async fn sign_in(state: &AppState, headers: &HeaderMap, passkey_id: i64) -> AppResult<Response> {
    let token = B64.encode(random_bytes::<32>());
    let now = now_ms();
    let device: String =
        headers.get(USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").chars().take(200).collect();
    sqlx::query(
        "INSERT INTO auth_sessions (token_hash, user_id, device, created_at, last_seen_at, verified_at, passkey_id) \
         VALUES (?, 1, ?, ?, ?, ?, ?)",
    )
    .bind(sha256_hex(&token))
    .bind(device)
    .bind(now)
    .bind(now)
    .bind(now)
    .bind(passkey_id)
    .execute(&state.db)
    .await?;
    let mut res =
        Json(AuthState { signed_in: true, setup_needed: false, signin: state.signin.is_some() }).into_response();
    res.headers_mut().insert(SET_COOKIE, set_cookie(state, &token));
    Ok(res)
}

/// Refuses a passkey ceremony on a deck that signs in through Fleetlayer.
fn passkeys_allowed(state: &AppState) -> AppResult<()> {
    if passkeys_on(state) {
        return Ok(());
    }
    Err(AppError::Conflict("this deck signs in through Fleetlayer's sign-in service, not with passkeys".into()))
}

async fn login_start(State(state): State<AppState>) -> AppResult<Json<Ceremony>> {
    passkeys_allowed(&state)?;
    let passkeys: Vec<Passkey> = load_passkeys(&state.db).await?.into_iter().map(|(_, p)| p).collect();
    if passkeys.is_empty() {
        return Err(AppError::Conflict("no passkey yet: register one with a setup code".into()));
    }
    let (options, auth) = state
        .webauthn
        .start_passkey_authentication(&passkeys)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("starting sign-in: {e}")))?;
    let ceremony = state.ceremonies.put(Pending::SignIn { state: auth });
    Ok(Json(Ceremony { ceremony, options: serde_json::to_value(options).map_err(anyhow::Error::from)? }))
}

async fn login_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CeremonyFinish>,
) -> AppResult<Response> {
    let Pending::SignIn { state: auth } = state.ceremonies.take(&req.ceremony)? else {
        return Err(AppError::BadRequest("that isn't a sign-in".into()));
    };
    let credential: PublicKeyCredential =
        serde_json::from_value(req.credential).map_err(|e| AppError::BadRequest(format!("the credential: {e}")))?;
    let result = state
        .webauthn
        .finish_passkey_authentication(&credential, &auth)
        .map_err(|e| AppError::Unauthorized(format!("the passkey didn't verify: {e}")))?;
    let used = B64.encode::<&[u8]>(result.cred_id().as_ref());
    let mut found = None;
    for (id, mut passkey) in load_passkeys(&state.db).await? {
        if credential_id(&passkey) == used {
            let now = now_ms();
            if passkey.update_credential(&result) == Some(true) {
                sqlx::query("UPDATE passkeys SET passkey = ? WHERE id = ?")
                    .bind(serde_json::to_string(&passkey).map_err(anyhow::Error::from)?)
                    .bind(id)
                    .execute(&state.db)
                    .await?;
            }
            sqlx::query("UPDATE passkeys SET last_used_at = ? WHERE id = ?")
                .bind(now)
                .bind(id)
                .execute(&state.db)
                .await?;
            found = Some(id);
            break;
        }
    }
    let id = found.ok_or_else(|| AppError::Unauthorized("that passkey was removed".into()))?;
    sign_in(&state, &headers, id).await
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    if let Some(token) = phone_token_of(&headers) {
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ? AND phone IS NOT NULL")
            .bind(sha256_hex(&token))
            .execute(&state.db)
            .await?;
        return Ok(
            Json(AuthState { signed_in: false, setup_needed: false, signin: state.signin.is_some() }).into_response()
        );
    }
    if let Some(token) = cookie_token(&headers) {
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
            .bind(sha256_hex(&token))
            .execute(&state.db)
            .await?;
    }
    let mut res =
        Json(AuthState { signed_in: false, setup_needed: false, signin: state.signin.is_some() }).into_response();
    res.headers_mut().insert(SET_COOKIE, clear_cookie(&state));
    Ok(res)
}

async fn list(State(state): State<AppState>, owner: Owner) -> AppResult<Json<Vec<PasskeyInfo>>> {
    let rows: Vec<(i64, Option<String>, i64, Option<i64>)> =
        sqlx::query_as("SELECT id, device_name, created_at, last_used_at FROM passkeys ORDER BY id")
            .fetch_all(&state.db)
            .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, name, created, used)| PasskeyInfo {
                id,
                device_name: name.unwrap_or_else(|| "passkey".into()),
                created_at: ts(created),
                last_used_at: ts_opt(used),
                this_device: owner.passkey_id == Some(id),
            })
            .collect(),
    ))
}

async fn rename(
    State(state): State<AppState>,
    _owner: Owner,
    Path(Id { id }): Path<Id>,
    Json(req): Json<PasskeyRename>,
) -> AppResult<()> {
    garde::Validate::validate(&req).map_err(bad)?;
    let res = sqlx::query("UPDATE passkeys SET device_name = ? WHERE id = ?")
        .bind(&req.device_name)
        .bind(id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("no passkey {id}")));
    }
    Ok(())
}

/// Remove a passkey and sign out every browser that used it. The last one stays: without it, only a setup code
/// gets back in.
async fn remove(State(state): State<AppState>, _owner: Owner, Path(Id { id }): Path<Id>) -> AppResult<()> {
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM passkeys").fetch_one(&state.db).await?;
    if count.0 <= 1 {
        return Err(AppError::Conflict("that's the only passkey: add another before removing it".into()));
    }
    let mut tx = crate::db::write_tx(&state.db).await?;
    sqlx::query("DELETE FROM auth_sessions WHERE passkey_id = ?").bind(id).execute(&mut *tx).await?;
    let res = sqlx::query("DELETE FROM passkeys WHERE id = ?").bind(id).execute(&mut *tx).await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("no passkey {id}")));
    }
    tx.commit().await?;
    Ok(())
}

/// How long the phone app's one-time code works, in seconds (the ceremonies' five minutes).
const PHONE_CODE_SECONDS: i64 = CEREMONY_TTL.as_secs() as i64;

/// A one-time code for the phone app, from a signed-in browser (the deck's `/phone` page). Not from a phone: a phone
/// can't let in another.
async fn phone_code(
    State(state): State<AppState>,
    owner: Owner,
    Query(q): Query<PhoneCodeQuery>,
) -> AppResult<Json<PhoneCode>> {
    garde::Validate::validate(&q).map_err(bad)?;
    let session_hash = match (owner.phone, owner.session_hash) {
        (None, Some(hash)) => hash,
        (Some(_), _) => {
            return Err(AppError::Forbidden("sign a phone in from a browser, not from another phone".into()));
        }
        (None, None) => {
            return Err(AppError::Conflict(
                "sign in with a passkey or Fleetlayer first: this browser has no session".into(),
            ));
        }
    };
    let code = state.ceremonies.put(Pending::Phone { session_hash, challenge: q.code_challenge });
    Ok(Json(PhoneCode { code, expires_in: PHONE_CODE_SECONDS }))
}

/// The phone app swaps its one-time code for a token of its own: a session like the browser's that let it in, with the
/// same passkey or Fleetlayer sign-in, while that browser's session still exists.
async fn phone_token(State(state): State<AppState>, Json(req): Json<PhoneTokenRequest>) -> AppResult<Json<PhoneToken>> {
    garde::Validate::validate(&req).map_err(bad)?;
    let Ok(Pending::Phone { session_hash, challenge }) = state.ceremonies.take(&req.code) else {
        return Err(AppError::Unauthorized("that code is unknown, used or expired: sign in again from the app".into()));
    };
    // A code made for an app's challenge works only with that app's verifier: one sent to another app (another can
    // claim ai.quietdeck.app on Android) is useless.
    if let Some(challenge) = challenge {
        let ok = req.code_verifier.as_deref().is_some_and(|v| B64.encode(Sha256::digest(v.as_bytes())) == challenge);
        if !ok {
            return Err(AppError::Unauthorized(
                "that code was made for another app: sign in again from the app".into(),
            ));
        }
    }
    let token = format!("{PHONE_TOKEN_PREFIX}{}", B64.encode(random_bytes::<32>()));
    let now = now_ms();
    let made = sqlx::query(
        "INSERT INTO auth_sessions (token_hash, user_id, device, created_at, last_seen_at, verified_at, passkey_id, \
         signin_sub, signin_sid, signin_handle, phone) \
         SELECT ?, user_id, ?, ?, ?, ?, passkey_id, signin_sub, signin_sid, signin_handle, ? FROM auth_sessions \
         WHERE token_hash = ? AND phone IS NULL",
    )
    .bind(sha256_hex(&token))
    .bind(&req.name)
    .bind(now)
    .bind(now)
    .bind(now)
    .bind(&req.name)
    .bind(&session_hash)
    .execute(&state.db)
    .await?;
    if made.rows_affected() != 1 {
        return Err(AppError::Unauthorized("the browser that let this phone in has signed out: sign in again".into()));
    }
    tracing::info!(phone = %req.name, "phone app signed in");
    Ok(Json(PhoneToken { token }))
}

/// The phones signed in to the deck.
async fn phones(State(state): State<AppState>, owner: Owner) -> AppResult<Json<Vec<PhoneInfo>>> {
    let rows: Vec<(i64, String, i64, i64, String)> = sqlx::query_as(
        "SELECT rowid, phone, created_at, last_seen_at, token_hash FROM auth_sessions WHERE phone IS NOT NULL \
         ORDER BY created_at",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, name, created, seen, hash)| PhoneInfo {
                id,
                name,
                created_at: ts(created),
                last_seen_at: ts(seen),
                this_device: owner.session_hash.as_deref() == Some(hash.as_str()),
            })
            .collect(),
    ))
}

/// Sign a phone out.
async fn remove_phone(State(state): State<AppState>, _owner: Owner, Path(Id { id }): Path<Id>) -> AppResult<()> {
    let res = sqlx::query("DELETE FROM auth_sessions WHERE rowid = ? AND phone IS NOT NULL")
        .bind(id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("no phone {id}")));
    }
    Ok(())
}

/// A one-time code for registering a passkey without being signed in.
pub async fn create_setup_code(db: &Db) -> anyhow::Result<String> {
    let code = crate::auth::new_enrolment_code();
    sqlx::query("INSERT INTO enrolment_codes (code_hash, expires_at, purpose) VALUES (?, ?, 'passkey')")
        .bind(sha256_hex(&normalise_code(&code)))
        .bind(now_ms() + SETUP_CODE_TTL_MS)
        .execute(db)
        .await?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passkeys_need_a_domain_name() {
        assert!(webauthn("https://deck.example.com").is_ok());
        assert!(webauthn("http://localhost:18080").is_ok());
        let e = webauthn("http://127.0.0.1:18080").err().unwrap().to_string();
        assert!(e.contains("domain name"), "{e}");
        assert!(webauthn("http://[::1]:8080").is_err());
    }

    #[test]
    fn the_cookie_is_found_among_others() {
        let mut h = HeaderMap::new();
        h.insert(COOKIE, HeaderValue::from_static("a=1; qd_auth=tok; b=2"));
        assert_eq!(cookie_token(&h).as_deref(), Some("tok"));
        h.insert(COOKIE, HeaderValue::from_static("qd_auth="));
        assert_eq!(cookie_token(&h), None);
    }

    #[test]
    fn the_relying_party_is_the_public_host() {
        webauthn("https://quietdeck.example.com").unwrap();
        webauthn("http://localhost:18080").unwrap();
        assert!(webauthn("not a url").is_err());
    }

    /// The phone app signs in through a signed-in browser: the browser's one-time code becomes a bearer token that
    /// acts as the owner (without the browser's origin check), works once, never as a cookie, and goes with the
    /// passkey behind it.
    #[tokio::test]
    async fn the_phone_app_signs_in_through_a_browser() {
        use http_body_util::BodyExt;
        use tower::ServiceExt;

        let state = AppState::for_tests().await;
        sqlx::query("INSERT INTO users (id, name, tailscale_login) VALUES (1, 'owner', 'owner')")
            .execute(&state.db)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO passkeys (id, user_id, credential_id, passkey, device_name, created_at) \
             VALUES (7, 1, 'cred-7', '{}', 'laptop', 0), (8, 1, 'cred-8', '{}', 'phone', 0)",
        )
        .execute(&state.db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth_sessions (token_hash, user_id, device, created_at, last_seen_at, verified_at, passkey_id) \
             VALUES (?, 1, 'Safari', ?, ?, ?, 7)",
        )
        .bind(sha256_hex("browser"))
        .bind(now_ms())
        .bind(now_ms())
        .bind(now_ms())
        .execute(&state.db)
        .await
        .unwrap();
        let (router, _) = crate::openapi::routes(state.clone());
        let app = router.with_state(state.clone());
        let send = |req: axum::http::Request<axum::body::Body>| {
            let app = app.clone();
            async move {
                let res = app.oneshot(req).await.unwrap();
                let status = res.status();
                let body = res.into_body().collect().await.unwrap().to_bytes();
                (status, serde_json::from_slice::<serde_json::Value>(&body).unwrap_or_default())
            }
        };
        let post = |uri: &str, auth: Option<&str>, body: serde_json::Value| {
            let mut req = axum::http::Request::post(uri).header("content-type", "application/json");
            match auth {
                Some(a) if a.starts_with("qd_auth=") => {
                    req = req.header("cookie", a).header("origin", "https://deck.example.com");
                }
                Some(a) => req = req.header("authorization", format!("Bearer {a}")),
                None => {}
            }
            req.body(axum::body::Body::from(body.to_string())).unwrap()
        };
        let get = |uri: &str, auth: &str| {
            let req = axum::http::Request::get(uri);
            let req = if auth.starts_with("qd_auth=") {
                req.header("cookie", auth)
            } else {
                req.header("authorization", format!("Bearer {auth}"))
            };
            req.body(axum::body::Body::empty()).unwrap()
        };

        // Signed out, no code; another site's page, no code.
        assert_eq!(send(post("/api/v1/auth/phone/code", None, serde_json::json!({}))).await.0, 401);
        let foreign = axum::http::Request::post("/api/v1/auth/phone/code")
            .header("cookie", "qd_auth=browser")
            .header("origin", "https://evil.example.com")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(send(foreign).await.0, 403);

        let (status, code) =
            send(post("/api/v1/auth/phone/code", Some("qd_auth=browser"), serde_json::json!({}))).await;
        assert_eq!(status, 200, "{code}");
        let code = code["code"].as_str().unwrap().to_string();
        let swap =
            |code: &str| post("/api/v1/auth/phone/token", None, serde_json::json!({ "code": code, "name": "iPhone" }));
        let (status, token) = send(swap(&code)).await;
        assert_eq!(status, 200, "{token}");
        let token = token["token"].as_str().unwrap().to_string();
        assert!(token.starts_with("qdp_"), "{token}");
        assert_eq!(send(swap(&code)).await.0, 401, "a code works once");

        // PKCE: a code made for the app's challenge works only with its verifier, and a bad challenge is refused.
        let verifier = "a-verifier-the-app-keeps-to-itself-0123456789abcdef";
        let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
        let bad = post("/api/v1/auth/phone/code?code_challenge=short", Some("qd_auth=browser"), serde_json::json!({}));
        assert_eq!(send(bad).await.0, 422, "a challenge that isn't S256-sized is refused");
        let pkce = |c: &str| {
            post(&format!("/api/v1/auth/phone/code?code_challenge={c}"), Some("qd_auth=browser"), serde_json::json!({}))
        };
        let pkce_swap = |code: &str, v: Option<&str>| {
            let mut body = serde_json::json!({ "code": code, "name": "iPhone" });
            if let Some(v) = v {
                body["code_verifier"] = v.into();
            }
            post("/api/v1/auth/phone/token", None, body)
        };
        let (_, c) = send(pkce(&challenge)).await;
        assert_eq!(send(pkce_swap(c["code"].as_str().unwrap(), None)).await.0, 401, "no verifier");
        let (_, c) = send(pkce(&challenge)).await;
        let other = "another-app-made-this-up-0123456789abcdef-0123456789";
        assert_eq!(send(pkce_swap(c["code"].as_str().unwrap(), Some(other))).await.0, 401, "another app's verifier");
        let (_, c) = send(pkce(&challenge)).await;
        let (status, t) = send(pkce_swap(c["code"].as_str().unwrap(), Some(verifier))).await;
        assert_eq!(status, 200, "{t}");
        // That phone is signed out again, so the rest of the test sees one phone.
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
            .bind(sha256_hex(t["token"].as_str().unwrap()))
            .execute(&state.db)
            .await
            .unwrap();

        // The token is the owner, for the owner's routes and the shared ones, and a phone's request needs no origin.
        let (status, info) = send(get("/api/v1/info", &token)).await;
        assert_eq!(status, 200, "{info}");
        let (status, phones) = send(get("/api/v1/phones", &token)).await;
        assert_eq!(status, 200, "{phones}");
        assert_eq!(phones[0]["name"], "iPhone");
        assert_eq!(phones[0]["this_device"], true);
        let (status, auth) = send(get("/api/v1/auth/state", &token)).await;
        assert_eq!((status, auth["signed_in"].clone()), (axum::http::StatusCode::OK, serde_json::json!(true)));

        // A phone can't let in another phone, nor add a passkey; its token isn't a cookie.
        assert_eq!(send(post("/api/v1/auth/phone/code", Some(&token), serde_json::json!({}))).await.0, 403);
        let register = post("/api/v1/auth/register/start", Some(&token), serde_json::json!({ "device_name": "x" }));
        assert_eq!(send(register).await.0, 403);
        assert_eq!(send(get("/api/v1/phones", &format!("qd_auth={token}"))).await.0, 401);
        assert_eq!(send(get("/api/v1/phones", "qdp_made-up")).await.0, 401);

        // Removing the passkey behind it signs the phone out.
        let remove = axum::http::Request::delete("/api/v1/passkeys/7")
            .header("cookie", "qd_auth=browser")
            .header("origin", "https://deck.example.com")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(send(remove).await.0, 200);
        assert_eq!(send(get("/api/v1/info", &token)).await.0, 401);
    }

    /// A phone signs itself out, and the owner signs a phone out from Settings.
    #[tokio::test]
    async fn phones_sign_out() {
        use tower::ServiceExt;

        let state = AppState::for_tests().await;
        sqlx::query("INSERT INTO users (id, name, tailscale_login) VALUES (1, 'owner', 'owner')")
            .execute(&state.db)
            .await
            .unwrap();
        let now = now_ms();
        sqlx::query(
            "INSERT INTO passkeys (id, user_id, credential_id, passkey, created_at) VALUES (7, 1, 'c', '{}', 0)",
        )
        .execute(&state.db)
        .await
        .unwrap();
        for (token, phone) in [("browser", None), ("qdp_one", Some("one")), ("qdp_two", Some("two"))] {
            sqlx::query(
                "INSERT INTO auth_sessions (token_hash, user_id, created_at, last_seen_at, verified_at, passkey_id, phone) \
                 VALUES (?, 1, ?, ?, ?, 7, ?)",
            )
            .bind(sha256_hex(token))
            .bind(now)
            .bind(now)
            .bind(now)
            .bind(phone)
            .execute(&state.db)
            .await
            .unwrap();
        }
        let (router, _) = crate::openapi::routes(state.clone());
        let app = router.with_state(state.clone());
        let status = |req: axum::http::Request<axum::body::Body>| {
            let app = app.clone();
            async move { app.oneshot(req).await.unwrap().status() }
        };
        let info = |token: &str| {
            axum::http::Request::get("/api/v1/info")
                .header("authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .unwrap()
        };
        let logout = axum::http::Request::post("/api/v1/auth/logout")
            .header("authorization", "Bearer qdp_one")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(status(logout).await, 200);
        assert_eq!(status(info("qdp_one")).await, 401);
        assert_eq!(status(info("qdp_two")).await, 200);
        let (id,): (i64,) =
            sqlx::query_as("SELECT rowid FROM auth_sessions WHERE phone = 'two'").fetch_one(&state.db).await.unwrap();
        let remove = axum::http::Request::delete(format!("/api/v1/phones/{id}"))
            .header("cookie", "qd_auth=browser")
            .header("origin", "https://deck.example.com")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(status(remove).await, 200);
        assert_eq!(status(info("qdp_two")).await, 401);
    }

    #[tokio::test]
    async fn setup_codes_are_one_time_and_only_for_passkeys() {
        let db = crate::db::memory().await;
        let code = create_setup_code(&db).await.unwrap();
        let hash = setup_code_valid(&db, &code.to_lowercase()).await.unwrap();
        assert!(crate::store::nodes::enrol(&db, &code, "laptop").await.is_err(), "not a node enrolment code");
        sqlx::query("UPDATE enrolment_codes SET used_at = 1 WHERE code_hash = ?")
            .bind(hash)
            .execute(&db)
            .await
            .unwrap();
        assert!(setup_code_valid(&db, &code).await.is_err());
    }
}
