mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

const PW: &str = "correct-horse-battery";
const NEW: &str = "a-brand-new-password";

async fn post(e: &Env, path: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
    call(&e.app, "POST", path, token, Some(body)).await
}

async fn sign_up(e: &Env, email: &str) -> (String, String) {
    let body = json!({"email": email, "password": PW, "name": "Ana", "org_name": "Ana Co"});
    let (st, v) = post(e, "/v1/auth/signup", None, body).await;
    assert_eq!(st, 200, "{v}");
    let get = |k: &str| v[k].as_str().unwrap().to_string();
    (get("token"), get("recovery_code"))
}

async fn recover(e: &Env, email: &str, code: &str, pw: &str) -> (StatusCode, Value) {
    post(
        e,
        "/v1/auth/recover",
        None,
        json!({"email": email, "code": code, "password": pw}),
    )
    .await
}

async fn login(e: &Env, email: &str, pw: &str) -> StatusCode {
    post(
        e,
        "/v1/auth/login",
        None,
        json!({"email": email, "password": pw}),
    )
    .await
    .0
}

#[tokio::test]
async fn code_from_sign_up_sets_a_new_password_once() {
    let e = env().await;
    let (token, code) = sign_up(&e, "ana@x.test").await;
    let (_, other_code) = sign_up(&e, "bob@x.test").await;
    assert_eq!(code.len(), 29);
    assert_ne!(code, other_code);

    // Someone else's code, a wrong code, an unknown address and a weak password all fail alike.
    let wrong = recover(&e, "ana@x.test", &other_code, NEW).await;
    assert_eq!(wrong.0, 400);
    assert_eq!(recover(&e, "nobody@x.test", &code, NEW).await, wrong);
    assert_eq!(recover(&e, "ana@x.test", "", NEW).await, wrong);
    assert_eq!(recover(&e, "ana@x.test", &code, "short").await.0, 400);
    assert_eq!(login(&e, "ana@x.test", PW).await, 200);

    // Typed the way people type it.
    let typed = format!(
        " {} ",
        code.to_lowercase().replace('-', " ").replace('0', "o")
    );
    let (st, v) = recover(&e, " Ana@X.test ", &typed, NEW).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(login(&e, "ana@x.test", PW).await, 401);
    assert_eq!(login(&e, "ana@x.test", NEW).await, 200);
    assert_eq!(
        call(&e.app, "GET", "/v1/auth/me", Some(&token), None)
            .await
            .0,
        401
    );

    // Used up, and replaced by the one in the answer.
    assert_eq!(recover(&e, "ana@x.test", &code, PW).await.0, 400);
    let next = v["recovery_code"].as_str().unwrap();
    assert_eq!(recover(&e, "ana@x.test", next, PW).await.0, 200);
}

#[tokio::test]
async fn older_accounts_can_make_a_code_with_their_password() {
    let e = env().await;
    let (token, first) = sign_up(&e, "ana@x.test").await;
    sqlx::query("UPDATE users SET recovery_hash = NULL")
        .execute(&e.state.db)
        .await
        .unwrap();
    assert_eq!(recover(&e, "ana@x.test", &first, NEW).await.0, 400);
    let me = |t: String| {
        let app = e.app.clone();
        async move { call(&app, "GET", "/v1/auth/me", Some(&t), None).await.1 }
    };
    assert_eq!(me(token.clone()).await["user"]["no_recovery_code"], true);

    let path = "/v1/auth/recovery-code";
    assert_eq!(post(&e, path, None, json!({"password": PW})).await.0, 401);
    assert_eq!(
        post(
            &e,
            path,
            Some(&token),
            json!({"password": "wrong-password"})
        )
        .await
        .0,
        403
    );
    let (st, v) = post(&e, path, Some(&token), json!({"password": PW})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(me(token).await["user"]["no_recovery_code"], false);
    assert_eq!(
        recover(&e, "ana@x.test", v["recovery_code"].as_str().unwrap(), NEW)
            .await
            .0,
        200
    );
}

#[tokio::test]
async fn guests_get_a_code_only_when_they_become_an_account_and_guessing_is_limited() {
    let e = env().await;
    let (_, g) = post(&e, "/v1/auth/guest", None, json!({})).await;
    assert!(g["recovery_code"].is_null());
    let t = g["token"].as_str().unwrap();
    assert_eq!(
        post(
            &e,
            "/v1/auth/recovery-code",
            Some(t),
            json!({"password": "!"})
        )
        .await
        .0,
        403
    );
    let body = json!({"email": "ana@x.test", "password": PW, "name": "Ana", "org_name": "Ana Co"});
    let (_, v) = post(&e, "/v1/auth/claim", Some(t), body).await;
    let code = v["recovery_code"].as_str().unwrap();
    assert_eq!(recover(&e, "ana@x.test", code, NEW).await.0, 200);

    for _ in 0..19 {
        assert_eq!(recover(&e, "ana@x.test", "AAAAA", NEW).await.0, 400);
    }
    assert_eq!(recover(&e, "ana@x.test", "AAAAA", NEW).await.0, 429);
}
