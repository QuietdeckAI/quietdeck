//! quietdeck-server as a library: the deck's modules and [`serve`], for the `quietdeck-server` binary and for
//! Quietdeck solo, which runs the deck and a node in one process.

pub mod api;
pub mod approvals;
pub mod auth;
pub mod board;
pub mod config;
pub mod control;
pub mod db;
pub mod documents;
pub mod due;
pub mod error;
pub mod events;
pub mod fleet_sessions;
pub mod fleetlayer;
pub mod fleetlayer_events;
pub mod fleetlayer_handoffs;
pub mod handoffs;
pub mod health;
pub mod hub;
pub mod mail;
pub mod mcp;
pub mod messages;
pub mod openapi;
pub mod ops;
pub mod overseer;
pub mod passkeys;
pub mod phone_push;
pub mod pings;
pub mod presence;
pub mod push;
pub mod reading;
pub mod relay;
pub mod reports;
pub mod rules;
pub mod runner;
pub mod signin;
pub mod solo;
pub mod state;
pub mod store;
pub mod web;
pub mod ws;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use tower_http::trace::TraceLayer;

use crate::config::{DeckConfig, Env};
use crate::state::AppState;

/// Run the deck until SIGTERM or Ctrl-C.
pub async fn serve(env: Env) -> anyhow::Result<()> {
    std::sync::LazyLock::force(&state::STARTED_AT);
    let config = DeckConfig::load(&env.data.config_path())?;
    let webauthn = passkeys::webauthn(&env.public_url)?;
    std::fs::create_dir_all(&env.data.data_dir)
        .map_err(|e| anyhow::anyhow!("the data directory {}: {e}", env.data.data_dir.display()))?;

    // Health answers 503 until the database is open and migrated.
    let ready = Arc::new(AtomicBool::new(false));
    // Solo: loopback only, checked before anything binds. No webhook receiver, since nothing outside can reach it.
    let local_only = match env.local_only {
        true => {
            let port = solo::loopback_port(&env.listen)?;
            Some(Arc::new(solo::LocalOnly::new(port, env.data.data_dir.join("solo"))?))
        }
        false => None,
    };
    let app_listener = tokio::net::TcpListener::bind(&env.listen).await?;

    let db = db::open(&env.data.db_path()).await?;
    ensure_owner(&db).await?;
    let signing_key = auth::signing_key(&db).await?;
    let pusher = match (&env.vapid_public_key, &env.vapid_private_key) {
        (Some(public), Some(private)) => {
            Some(Arc::new(push::Pusher::new(public, private, env.vapid_subject.as_deref(), &env.public_url)?))
        }
        _ => {
            tracing::warn!("no VAPID keys: web push is off");
            None
        }
    };
    // Told once SIGTERM or Ctrl-C arrives: the servers stop taking connections, and the long-lived ones (nodes' links,
    // the web app's event streams) close at once, so a rolling deploy's new deck takes over in about a second instead
    // of after Kubernetes' grace period.
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        shutdown().await;
        tracing::info!("stopping: closing node links and event streams");
        let _ = stop_tx.send(true);
    });
    let state = AppState {
        db,
        config: Arc::new(config),
        // Solo's gate admits only the person's own browser (a session from a login link) and token holders, so the
        // app behind it treats a browser as the signed-in owner, as a development deck does.
        dev_trust_local: env.dev_trust_local || local_only.is_some(),
        signing_key: Arc::new(signing_key),
        hub: Arc::default(),
        public_url: env.public_url.clone(),
        webauthn: Arc::new(webauthn),
        ceremonies: Arc::default(),
        events: tokio::sync::broadcast::channel(256).0,
        release: Arc::default(),
        pusher,
        fleetlayer: match (&env.fleetlayer_url, &env.fleetlayer_token) {
            (Some(url), Some(token)) => Some(Arc::new(fleetlayer::Client::new(url, token)?)),
            (Some(_), None) | (None, Some(_)) => {
                tracing::warn!(
                    "QUIETDECK_FLEETLAYER_URL and QUIETDECK_FLEETLAYER_TOKEN go together: Fleetlayer is off"
                );
                None
            }
            (None, None) => None,
        },
        signin: signin::Signin::from_env(&env)?.map(Arc::new),
        stopping: stop_rx.clone(),
        runner_health: Arc::default(),
        solo: local_only.is_some(),
    };
    if env.dev_trust_local {
        tracing::warn!("QUIETDECK_DEV_TRUST_LOCAL is on: every browser request counts as the signed-in owner");
    }
    tokio::spawn(ops::releaser(state.clone()));
    tokio::spawn(ops::stuck_watch(state.clone()));
    tokio::spawn(reading::ticker(state.clone()));
    tokio::spawn(fleetlayer::ticker(state.clone()));
    tokio::spawn(fleetlayer_handoffs::ticker(state.clone()));
    let heartbeat = fleetlayer_events::Heartbeat::from_env(
        env.alert_heartbeat_channel.as_deref(),
        env.alert_heartbeat_url.as_deref(),
        env.alert_heartbeat_token.as_deref(),
    );
    let handled = fleetlayer_events::Handled::from_env(env.fleetlayer_handled_channels.as_deref());
    tokio::spawn(fleetlayer_events::ticker(state.clone(), env.fleetlayer_room_channels.clone(), heartbeat, handled));
    tokio::spawn(overseer::ticker(state.clone()));
    tokio::spawn(board::ticker(state.clone()));
    let presence_target = env.fleetlayer_presence.as_deref().and_then(presence::target);
    if env.fleetlayer_presence.is_some() && presence_target.is_none() {
        tracing::warn!("QUIETDECK_FLEETLAYER_PRESENCE is <person>@<node> (nathan@agents-presence): presence is off");
    }
    tokio::spawn(presence::ticker(state.clone(), presence_target));
    match (&env.fleetlayer_url, &env.fleetlayer_approve_token) {
        (Some(url), Some(token)) => {
            let tenant = env.fleetlayer_tenant.as_deref().unwrap_or("default");
            let a =
                approvals::Approver::new(url, token, env.fleetlayer_signin_url.as_deref(), tenant, &env.public_url)?;
            let _ = approvals::APPROVER.set(a);
            if env.fleetlayer_signin_url.is_none() {
                tracing::warn!(
                    "QUIETDECK_FLEETLAYER_SIGNIN_URL isn't set: Fleetlayer requests can be decided on the deck, but \
                     opening an admin window (which needs the passkey page) can't"
                );
            }
        }
        (None, Some(_)) => tracing::warn!(
            "QUIETDECK_FLEETLAYER_APPROVE_TOKEN needs QUIETDECK_FLEETLAYER_URL: Fleetlayer requests stay off the deck"
        ),
        _ => {}
    }
    match (&env.fleetlayer_url, &env.fleetlayer_send_token) {
        (Some(url), Some(token)) => {
            let _ = relay::FLEETLAYER.set(fleetlayer::Sender::new(url, token)?);
            tracing::info!("the deck's words to sessions go through Fleetlayer as service:quietdeck");
        }
        (None, Some(_)) => tracing::warn!(
            "QUIETDECK_FLEETLAYER_SEND_TOKEN needs QUIETDECK_FLEETLAYER_URL: not sending through Fleetlayer"
        ),
        _ => {}
    }
    match (&env.fleetlayer_url, &env.fleetlayer_delegate_token) {
        (Some(url), Some(token)) => {
            let _ = fleetlayer::SAYER.set(fleetlayer::Sayer::new(url, token)?);
            tracing::info!("the person's Work answers are typed into sessions as theirs, through Fleetlayer");
        }
        (None, Some(_)) => tracing::warn!("QUIETDECK_FLEETLAYER_DELEGATE_TOKEN needs QUIETDECK_FLEETLAYER_URL"),
        _ => {}
    }
    if let Some(owner) = env.fleetlayer_signin_owner.as_deref().map(str::trim).filter(|o| o.starts_with("p_")) {
        let _ = reports::OWNER_PERSON.set(owner.to_string());
    }
    tokio::spawn(reports::pending_says_ticker(state.clone()));
    tokio::spawn(reports::nudge_ticker(state.clone()));
    ready.store(true, Ordering::SeqCst);

    let health = {
        let ready = ready.clone();
        move || {
            let ready = ready.clone();
            async move {
                if ready.load(Ordering::SeqCst) {
                    (StatusCode::OK, "ok")
                } else {
                    (StatusCode::SERVICE_UNAVAILABLE, "starting")
                }
            }
        }
    };
    let mut app = Router::new()
        .route("/healthz", get(health))
        .route("/healthz/runners", get(crate::health::runners))
        .route("/healthz/overseer", get(crate::overseer::health))
        .route("/.well-known/quietdeck", get(well_known))
        .merge(signin::router())
        .merge(openapi::routes(state.clone()).0)
        .nest_service("/mcp", mcp::service(state.clone()));
    if local_only.is_some() {
        app = app.merge(solo::router());
    }
    let mut app = match env.ui_dir.clone() {
        Some(dir) => {
            tracing::info!(dir = %dir.display(), "serving the frontend in QUIETDECK_UI_DIR, not the built-in web app");
            let dir = Arc::new(dir);
            app.fallback(move |uri: axum::http::Uri| web::serve_dir(dir.clone(), uri))
        }
        None => app.fallback(web::serve),
    }
    .with_state(state.clone());
    if let Some(lo) = local_only {
        app = app.layer(axum::middleware::from_fn_with_state(lo, solo::guard));
    }
    let app = app.layer(TraceLayer::new_for_http());

    let app_server = axum::serve(app_listener, app).with_graceful_shutdown(state::until_stopping(stop_rx.clone()));
    if state.solo {
        tracing::info!(listen = %env.listen, "solo deck serving, on this machine only");
    } else {
        tracing::info!(listen = %env.listen, "deck serving");
    }
    app_server.await?;
    Ok(())
}

/// The owner's user row. One owner per deck; the columns for teams wait for teams.
async fn ensure_owner(db: &db::Db) -> anyhow::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO users (id, name, tailscale_login) VALUES (1, 'owner', 'owner')")
        .execute(db)
        .await?;
    Ok(())
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

/// Says this address is a Quietdeck deck, without signing in: the phone app checks it before opening sign-in, so an
/// address that's something else (another service's dashboard) is refused with a reason instead of signing in there.
/// Fleetlayer's control plane does the same at `/.well-known/fleetlayer`.
async fn well_known() -> axum::Json<serde_json::Value> {
    axum::Json(well_known_body())
}

fn well_known_body() -> serde_json::Value {
    serde_json::json!({
        "service": "quietdeck",
        "version": env!("CARGO_PKG_VERSION"),
        "api": openapi::API_VERSION,
        "phone_signin": "/phone",
        // The commit the image was built from, public like the rest (the source is): scripts/smoke checks that a
        // deploy really serves it. Null in a build without QUIETDECK_COMMIT.
        "commit": state::COMMIT,
    })
}

#[cfg(test)]
mod well_known_tests {
    #[test]
    fn says_it_is_quietdeck() {
        let body = super::well_known_body();
        assert_eq!(body["service"], "quietdeck");
        assert_eq!(body["api"], super::openapi::API_VERSION);
        assert_eq!(body["phone_signin"], "/phone");
        assert_eq!(body["commit"], serde_json::json!(super::state::COMMIT));
    }
}
