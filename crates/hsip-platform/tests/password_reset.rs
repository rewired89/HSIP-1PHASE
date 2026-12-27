mod common;
use axum::http::StatusCode;
use common::*;
use hsip_platform::config::{Config, EmailCfg};
use serde_json::{json, Value};
use wiremock::{
    matchers::{method, path},
    Mock, MockServer, ResponseTemplate,
};

const OLD: &str = "correct-horse-battery";
const NEW: &str = "a-brand-new-password";

async fn setup() -> (MockServer, Env) {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/emails"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "e1"})))
        .mount(&mock)
        .await;
    let mut c = Config::for_tests();
    c.email = Some(EmailCfg {
        api_url: mock.uri(),
        api_key: "re_key".into(),
        from: "HSIP <noreply@example.com>".into(),
    });
    let e = env_with(c).await;
    (mock, e)
}

/// Emails sent so far, once there are at least `n` (the link is sent after the answer).
async fn emails(mock: &MockServer, n: usize) -> Vec<Value> {
    for _ in 0..100 {
        let got = mock.received_requests().await.unwrap();
        if got.len() >= n {
            return got
                .iter()
                .map(|r| serde_json::from_slice(&r.body).unwrap())
                .collect();
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("expected {n} emails");
}

fn token_in(mail: &Value) -> String {
    let text = mail["text"].as_str().unwrap();
    let at = text.find("/reset-password#").expect("link in email") + "/reset-password#".len();
    text[at..].split_whitespace().next().unwrap().to_string()
}

async fn forgot(e: &Env, email: &str) -> (StatusCode, Value) {
    call(
        &e.app,
        "POST",
        "/v1/auth/forgot-password",
        None,
        Some(json!({"email": email})),
    )
    .await
}

async fn reset(e: &Env, token: &str, password: &str) -> StatusCode {
    let body = json!({"token": token, "password": password});
    call(&e.app, "POST", "/v1/auth/reset-password", None, Some(body))
        .await
        .0
}

async fn login(e: &Env, password: &str) -> StatusCode {
    let body = json!({"email": "o@reset.test", "password": password});
    call(&e.app, "POST", "/v1/auth/login", None, Some(body))
        .await
        .0
}

#[tokio::test]
async fn emailed_link_sets_a_new_password_once_and_signs_out_everywhere() {
    let (mock, e) = setup().await;
    let t = signup(&e, "o@reset.test", "Reset Co").await;
    let other = signup(&e, "other@reset.test", "Other Co").await;

    // Two links asked for; both go to the account's own address.
    assert_eq!(forgot(&e, " O@Reset.test ").await.0, 200);
    assert_eq!(forgot(&e, "o@reset.test").await.0, 200);
    let mails = emails(&mock, 2).await;
    assert!(mails.iter().all(|m| m["to"] == json!(["o@reset.test"])));
    let (a, b) = (token_in(&mails[0]), token_in(&mails[1]));

    // Only the hash of a link is stored.
    let stored: i64 = sqlx::Row::get(
        &sqlx::query("SELECT COUNT(*) FROM password_resets WHERE token_hash = $1")
            .bind(&a)
            .fetch_one(&e.state.db)
            .await
            .unwrap(),
        0,
    );
    assert_eq!(stored, 0);

    // A weak password or a made-up token changes nothing and does not use up the link.
    assert_eq!(reset(&e, &a, "short").await, 400);
    assert_eq!(reset(&e, "hsr_made_up", NEW).await, 400);
    assert_eq!(login(&e, OLD).await, 200);

    assert_eq!(reset(&e, &a, NEW).await, 200);
    assert_eq!(login(&e, OLD).await, 401);
    assert_eq!(login(&e, NEW).await, 200);
    // The old session is gone, another user's is not.
    assert_eq!(
        call(&e.app, "GET", "/v1/auth/me", Some(&t.token), None)
            .await
            .0,
        401
    );
    assert_eq!(
        call(&e.app, "GET", "/v1/auth/me", Some(&other.token), None)
            .await
            .0,
        200
    );
    // Neither link works again, including the one never opened.
    assert_eq!(reset(&e, &a, OLD).await, 400);
    assert_eq!(reset(&e, &b, OLD).await, 400);
    // The owner is told.
    let mails = emails(&mock, 3).await;
    assert_eq!(mails[2]["subject"], "Your HSIP password was changed");
}

#[tokio::test]
async fn expired_link_is_refused() {
    let (mock, e) = setup().await;
    signup(&e, "o@reset.test", "Reset Co").await;
    forgot(&e, "o@reset.test").await;
    let token = token_in(&emails(&mock, 1).await[0]);
    sqlx::query("UPDATE password_resets SET expires_at = 1")
        .execute(&e.state.db)
        .await
        .unwrap();
    assert_eq!(reset(&e, &token, NEW).await, 400);
    assert_eq!(login(&e, OLD).await, 200);
}

#[tokio::test]
async fn unknown_address_gets_the_same_answer_and_requests_are_limited() {
    let (mock, e) = setup().await;
    signup(&e, "o@reset.test", "Reset Co").await;
    let unknown = forgot(&e, "nobody@reset.test").await;
    let known = forgot(&e, "o@reset.test").await;
    assert_eq!(unknown, known);
    let mails = emails(&mock, 1).await;
    assert!(mails.iter().all(|m| m["to"] == json!(["o@reset.test"])));

    // Three an hour per address, whether or not it has an account.
    for who in ["nobody@reset.test", "o@reset.test"] {
        assert_eq!(forgot(&e, who).await.0, 200);
        assert_eq!(forgot(&e, who).await.0, 200);
        assert_eq!(forgot(&e, who).await.0, 429);
    }
}

#[tokio::test]
async fn without_email_configured_the_request_says_so() {
    let e = env().await;
    signup(&e, "o@reset.test", "Reset Co").await;
    assert_eq!(forgot(&e, "o@reset.test").await.0, 400);
}
