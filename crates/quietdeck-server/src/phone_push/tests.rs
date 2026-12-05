use std::sync::{Arc, Mutex};

use axum::Json;
use axum::http::StatusCode;
use axum::routing::post as post_route;

use super::*;

/// A relay that records the pushes it's sent and answers `status`.
async fn fake_relay(status: StatusCode) -> (String, Arc<Mutex<Vec<Value>>>) {
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = got.clone();
    let router = axum::Router::new().route(
        "/v1/push",
        post_route(move |Json(v): Json<Value>| {
            let g = g.clone();
            async move {
                g.lock().unwrap().push(v);
                (status, Json(json!({})))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, got)
}

fn open(identity: &age::pq::Identity, sealed: &str) -> Value {
    let bytes = base64::engine::general_purpose::STANDARD.decode(sealed).unwrap();
    serde_json::from_slice(&age::decrypt(identity, &bytes).unwrap()).unwrap()
}

/// A signed-in phone, as `auth_sessions` has it.
async fn phone(db: &Db, hash: &str) {
    sqlx::query("INSERT OR IGNORE INTO users (id, name, tailscale_login) VALUES (1, 'owner', 'owner')")
        .execute(db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO auth_sessions (token_hash, user_id, device, created_at, last_seen_at, verified_at, phone) \
         VALUES (?, 1, 'phone', 0, ?, 0, 'iPhone')",
    )
    .bind(hash)
    .bind(now_ms())
    .execute(db)
    .await
    .unwrap();
}

fn note(body: &str) -> Note {
    Note { title: "Billing".into(), body: body.into(), open: json!({"ping": 7}), thread: Some("work:t1".into()) }
}

#[test]
fn a_sealed_push_opens_with_the_phones_identity_only() {
    let id = age::pq::Identity::generate();
    let sealed = seal(&id.to_public().to_string(), &plaintext(&note("The refund went through"), 1_000)).unwrap();
    let v = open(&id, &sealed);
    assert_eq!((v["kind"].as_str(), v["title"].as_str()), (Some("ping"), Some("Billing")));
    assert_eq!(
        (v["body"].as_str(), v["open"]["ping"].as_i64(), v["at"].as_i64()),
        (Some("The refund went through"), Some(7), Some(1_000))
    );
    let other = age::pq::Identity::generate();
    let bytes = base64::engine::general_purpose::STANDARD.decode(&sealed).unwrap();
    assert!(age::decrypt(&other, &bytes).is_err());
    assert!(seal("age1notpq", b"x").is_err());
}

#[test]
fn a_long_ping_is_shortened_to_fit_the_relays_limit() {
    let text = plaintext(&note(&"word ".repeat(400)), 0);
    assert!(text.len() <= MAX_PLAINTEXT, "{}", text.len());
    let id = age::pq::Identity::generate();
    // Sealed and in base64, it stays within the relay's MAX_SEALED of 3600 characters.
    assert!(seal(&id.to_public().to_string(), &text).unwrap().len() <= 3600);
}

#[tokio::test]
async fn a_ping_goes_sealed_to_each_phone_and_a_gone_handle_is_forgotten() {
    let db = crate::db::memory().await;
    let (relay, got) = fake_relay(StatusCode::OK).await;
    let (gone_relay, _) = fake_relay(StatusCode::GONE).await;
    let relays = vec![relay.clone(), gone_relay.clone()];
    let id = age::pq::Identity::generate();
    let push = |relay: &str| PhonePush {
        relay: format!("{relay}/"),
        handle: "ph_abc".into(),
        recipient: id.to_public().to_string(),
    };
    phone(&db, "kept").await;
    phone(&db, "gone").await;
    register(&db, &relays, "kept", &push(&relay)).await.unwrap();
    register(&db, &relays, "gone", &push(&gone_relay)).await.unwrap();

    let sent = send_all(&db, &relays, &note("Look at sc-1")).await.unwrap();
    assert_eq!(sent, Pushed { phones: 2, delivered: 1 });
    let pushed = got.lock().unwrap().clone();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0]["handle"], "ph_abc");
    assert!(pushed[0]["collapse"].as_str().unwrap().starts_with('p'), "the thread, hashed");
    assert_eq!(open(&id, pushed[0]["sealed"].as_str().unwrap())["body"], "Look at sc-1");
    let left: Vec<(String,)> = sqlx::query_as("SELECT token_hash FROM phone_push").fetch_all(&db).await.unwrap();
    assert_eq!(left, vec![("kept".to_string(),)]);

    // A phone unused past IDLE_MS has signed out in all but name: it's forgotten before the next ping.
    let old = now_ms() - IDLE_MS - 1;
    sqlx::query("UPDATE auth_sessions SET last_seen_at = ? WHERE token_hash = 'kept'")
        .bind(old)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(send_all(&db, &relays, &note("x")).await.unwrap(), Pushed { phones: 0, delivered: 0 });
    let left: Vec<(String,)> = sqlx::query_as("SELECT token_hash FROM phone_push").fetch_all(&db).await.unwrap();
    assert!(left.is_empty());
    sqlx::query("UPDATE auth_sessions SET last_seen_at = ? WHERE token_hash = 'kept'")
        .bind(now_ms())
        .execute(&db)
        .await
        .unwrap();
    register(&db, &relays, "kept", &push(&relay)).await.unwrap();

    // Signing the phone out takes its push with it.
    sqlx::query("DELETE FROM auth_sessions WHERE token_hash = 'kept'").execute(&db).await.unwrap();
    assert_eq!(send_all(&db, &relays, &note("x")).await.unwrap(), Pushed::default());
}

#[tokio::test]
async fn only_a_relay_deck_yaml_lists_and_a_real_recipient_are_taken() {
    let db = crate::db::memory().await;
    phone(&db, "h").await;
    let relays = vec![DEFAULT_RELAY.to_string()];
    let recipient = age::pq::Identity::generate().to_public().to_string();
    let p = |relay: &str, recipient: &str| PhonePush {
        relay: relay.into(),
        handle: "ph_x".into(),
        recipient: recipient.into(),
    };
    let refused = register(&db, &relays, "h", &p("https://evil.example", &recipient)).await.unwrap_err();
    assert!(refused.contains("isn't a push relay this deck uses"), "{refused}");
    let refused = register(&db, &relays, "h", &p(DEFAULT_RELAY, "age1pq1nope")).await.unwrap_err();
    assert!(refused.contains("post-quantum"), "{refused}");
    register(&db, &relays, "h", &p(DEFAULT_RELAY, &recipient)).await.unwrap();
    // Again, with a new handle: one row, updated.
    register(&db, &relays, "h", &PhonePush { handle: "ph_y".into(), ..p(DEFAULT_RELAY, &recipient) }).await.unwrap();
    let rows: Vec<(String,)> = sqlx::query_as("SELECT handle FROM phone_push").fetch_all(&db).await.unwrap();
    assert_eq!(rows, vec![("ph_y".to_string(),)]);
    unregister(&db, "h").await.unwrap();
    assert!(sqlx::query("SELECT 1 FROM phone_push").fetch_optional(&db).await.unwrap().is_none());
}
