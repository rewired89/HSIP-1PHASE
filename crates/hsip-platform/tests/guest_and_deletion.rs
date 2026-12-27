mod common;
use axum::http::StatusCode;
use common::*;
use hsip_platform::{anchor, removal};
use serde_json::{json, Value};
use sqlx::Row;

const PW: &str = "correct-horse-battery";

async fn guest(e: &Env) -> (Tenant, Value) {
    let (st, v) = call(&e.app, "POST", "/v1/auth/guest", None, None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let t = Tenant {
        token: v["token"].as_str().unwrap().into(),
        org: v["org_id"].as_str().unwrap().into(),
    };
    (t, v)
}

async fn record(e: &Env, key: &str, n: u8) -> Value {
    let body = json!({"actor": "bot", "action": "a.b", "payload_hash": format!("{n:064x}")});
    let (st, v) = call(&e.app, "POST", "/v1/ingest", Some(key), Some(body)).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    v
}

async fn delete(e: &Env, token: &str, password: &str) -> (StatusCode, Value) {
    let body = json!({"password": password});
    call(
        &e.app,
        "POST",
        "/v1/auth/delete-account",
        Some(token),
        Some(body),
    )
    .await
}

async fn count(e: &Env, sql: &'static str) -> i64 {
    sqlx::query(sql)
        .fetch_one(&e.state.db)
        .await
        .unwrap()
        .get(0)
}

#[tokio::test]
async fn deleting_an_account_removes_it_and_keeps_other_customers_proofs_valid() {
    let e = env().await;
    let gone = signup(&e, "gone@x.test", "Gone Co").await;
    let stays = signup(&e, "stays@x.test", "Stays Co").await;
    let (gs, ss) = (
        stream(&e, &gone, "Gone log").await,
        stream(&e, &stays, "Stays log").await,
    );
    let (gk, _) = api_key(&e, &gone, "ingest", Some(&gs)).await;
    let (sk, _) = api_key(&e, &stays, "ingest", Some(&ss)).await;
    let (sr, _) = api_key(&e, &stays, "read", Some(&ss)).await;
    // Interleaved, so both organizations share one batch.
    let mut kept = Vec::new();
    for n in 0..4 {
        record(&e, &gk, n).await;
        kept.push(
            record(&e, &sk, 10 + n).await["proof_id"]
                .as_str()
                .unwrap()
                .to_string(),
        );
    }
    assert!(anchor::run_cycle(&e.state, &[]).await.unwrap() >= 8);
    record(&e, &gk, 9).await; // one not anchored yet

    assert_eq!(delete(&e, &gone.token, "wrong-password-1").await.0, 403);
    assert_eq!(delete(&e, &gone.token, PW).await.0, 200);

    for id in &kept {
        let (st, v) = call(&e.app, "GET", &format!("/v1/proofs/{id}"), Some(&sr), None).await;
        assert_eq!(st, StatusCode::OK, "{v}");
        let (_, r) = call(
            &e.app,
            "POST",
            "/v1/verify",
            None,
            Some(v["bundle"].clone()),
        )
        .await;
        assert!(v["bundle"]["anchor"].is_object());
        assert_eq!(r["valid"], true, "{r}");
    }
    // Nothing of the deleted account is left, in any table that names one.
    for t in [
        "memberships",
        "invites",
        "api_keys",
        "shares",
        "mandates",
        "evidence_exports",
        "checkpoints",
        "usage_monthly",
        "leads",
        "streams",
        "proofs",
    ] {
        let n: i64 = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM {t} WHERE org_id = $1"
        )))
        .bind(&gone.org)
        .fetch_one(&e.state.db)
        .await
        .unwrap()
        .get(0);
        assert_eq!(n, 0, "{t}");
    }
    assert_eq!(
        count(&e, "SELECT COUNT(*) FROM users WHERE email = 'gone@x.test'").await,
        0
    );
    assert_eq!(
        call(&e.app, "GET", "/v1/auth/me", Some(&gone.token), None)
            .await
            .0,
        401
    );
    let body = json!({"actor": "bot", "action": "a.b", "payload_hash": "0".repeat(64)});
    assert_eq!(
        call(&e.app, "POST", "/v1/ingest", Some(&gk), Some(body))
            .await
            .0,
        401
    );
    // The address is free again, and later batches still work.
    signup(&e, "gone@x.test", "Back Again").await;
    record(&e, &sk, 77).await;
    assert!(anchor::run_cycle(&e.state, &[]).await.unwrap() >= 1);
}

#[tokio::test]
async fn deletion_stops_for_teammates_and_paid_plans() {
    let e = env().await;
    let boss = signup(&e, "boss@x.test", "Shared Co").await;
    let (_, inv) = call(
        &e.app,
        "POST",
        &format!("/v1/orgs/{}/invites", boss.org),
        Some(&boss.token),
        Some(json!({"email": "dev@x.test", "role": "developer"})),
    )
    .await;
    let link = inv["invite_url"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();
    let (_, dev) = call(
        &e.app,
        "POST",
        "/v1/auth/accept-invite",
        None,
        Some(json!({"token": link, "name": "Dev", "password": PW})),
    )
    .await;
    let dev = dev["token"].as_str().unwrap();

    let (st, v) = delete(&e, &boss.token, PW).await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Shared Co"));
    // A teammate leaving deletes only themselves.
    assert_eq!(delete(&e, dev, PW).await.0, 200);
    assert_eq!(
        call(
            &e.app,
            "GET",
            &format!("/v1/orgs/{}", boss.org),
            Some(&boss.token),
            None
        )
        .await
        .0,
        200
    );

    sqlx::query(
        "UPDATE organizations SET plan = 'team', stripe_subscription_id = 'sub_1' WHERE id = $1",
    )
    .bind(&boss.org)
    .execute(&e.state.db)
    .await
    .unwrap();
    let (st, v) = delete(&e, &boss.token, PW).await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("subscription"));
    sqlx::query("UPDATE organizations SET plan = 'free' WHERE id = $1")
        .bind(&boss.org)
        .execute(&e.state.db)
        .await
        .unwrap();
    assert_eq!(delete(&e, &boss.token, PW).await.0, 200);
}

#[tokio::test]
async fn guest_can_try_it_but_not_email_or_pay() {
    let e = env().await;
    let (g, v) = guest(&e).await;
    assert!(v["user"]["guest_expires_at"].is_i64());
    let sid = stream(&e, &g, "Try").await;
    let (key, _) = api_key(&e, &g, "ingest", Some(&sid)).await;
    record(&e, &key, 1).await;
    for (path, body) in [
        ("invites", json!({"email": "a@x.test", "role": "developer"})),
        ("plan-request", json!({"plan": "team", "message": ""})),
        (
            "service-request",
            json!({"service": "dedicated", "message": ""}),
        ),
        ("billing/checkout", json!({"plan": "team"})),
        ("billing/portal", json!({})),
    ] {
        let (st, v) = call(
            &e.app,
            "POST",
            &format!("/v1/orgs/{}/{path}", g.org),
            Some(&g.token),
            Some(body),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{path} {v}");
    }
    let (st, _) = call(
        &e.app,
        "POST",
        "/v1/orgs",
        Some(&g.token),
        Some(json!({"name": "Second"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    // Nobody can sign in as a guest with a password.
    let login = json!({"email": v["user"]["email"], "password": "!"});
    assert_eq!(
        call(&e.app, "POST", "/v1/auth/login", None, Some(login))
            .await
            .0,
        401
    );
    // Guests are counted apart from customers.
    let op = e.state.cfg.operator_key.clone().unwrap();
    let (_, o) = call(&e.app, "GET", "/v1/operator/overview", Some(&op), None).await;
    assert_eq!(o["totals"]["guests"], 1);
    assert_eq!(o["totals"]["users"], 0);
    assert_eq!(o["orgs"], json!([]));
    // A guest can leave early, without a password.
    assert_eq!(delete(&e, &g.token, "").await.0, 200);
    assert_eq!(count(&e, "SELECT COUNT(*) FROM organizations").await, 0);
}

#[tokio::test]
async fn guest_keeps_everything_when_claiming_and_loses_it_when_time_is_up() {
    let e = env().await;
    signup(&e, "taken@x.test", "Taken Co").await;
    let (keep, _) = guest(&e).await;
    let sid = stream(&e, &keep, "Try").await;
    let (key, _) = api_key(&e, &keep, "ingest", Some(&sid)).await;
    record(&e, &key, 1).await;
    let (lose, _) = guest(&e).await;

    let form =
        |email: &str| json!({"email": email, "password": PW, "name": "Ana", "org_name": "Ana"});
    let claim = |t: String, b: Value| {
        let app = e.app.clone();
        async move { call(&app, "POST", "/v1/auth/claim", Some(&t), Some(b)).await }
    };
    assert_eq!(claim(keep.token.clone(), form("taken@x.test")).await.0, 409);
    let (st, v) = claim(keep.token.clone(), form("ana@x.test")).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let token = v["token"].as_str().unwrap().to_string();
    // The old guest session ends, and a claimed account cannot be claimed twice.
    assert_eq!(
        call(&e.app, "GET", "/v1/auth/me", Some(&keep.token), None)
            .await
            .0,
        401
    );
    assert_eq!(claim(token.clone(), form("b@x.test")).await.0, 400);

    // A day later.
    sqlx::query("UPDATE users SET guest_expires_at = 1 WHERE guest_expires_at IS NOT NULL")
        .execute(&e.state.db)
        .await
        .unwrap();
    assert_eq!(
        call(&e.app, "GET", "/v1/auth/me", Some(&lose.token), None)
            .await
            .0,
        401
    );
    assert_eq!(removal::sweep_guests(&e.state).await.unwrap(), 1);
    assert_eq!(removal::sweep_guests(&e.state).await.unwrap(), 0);

    record(&e, &key, 2).await; // the claimed workspace's key still works
    let login = json!({"email": "ana@x.test", "password": PW});
    assert_eq!(
        call(&e.app, "POST", "/v1/auth/login", None, Some(login))
            .await
            .0,
        200
    );
    let (_, list) = call(
        &e.app,
        "GET",
        &format!("/v1/orgs/{}/streams/{sid}/integrity", keep.org),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(list["intact"], true);
    assert_eq!(list["checked"], 2);
}

#[tokio::test]
async fn guest_passes_are_limited_per_address() {
    let e = env().await;
    for _ in 0..5 {
        guest(&e).await;
    }
    let (st, _) = call(&e.app, "POST", "/v1/auth/guest", None, None).await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
}
