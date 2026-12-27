//! Sign-up, sign-in, sessions and invitation acceptance.

use axum::{extract::State, http::HeaderMap, Json};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::{
    audit, auth, crypto,
    db::now_ms,
    errors::{ApiError, ApiResult},
    removal,
    state::AppState,
};

const SESSION_TTL_MS: i64 = 14 * 24 * 3600 * 1000;
const RESET_TTL_MS: i64 = 3600 * 1000;
const GUEST_TTL_MS: i64 = 24 * 3600 * 1000;
/// Guest passes alive at once, so they cannot fill the database.
const MAX_GUESTS: i64 = 1000;

#[derive(Serialize)]
pub struct OrgSummary {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub role: String,
    pub plan: String,
}

fn valid_email(e: &str) -> bool {
    let e = e.trim();
    e.len() <= 254
        && e.len() >= 5
        && e.matches('@').count() == 1
        && !e.starts_with('@')
        && !e.ends_with('@')
        && e.contains('.')
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let t = out.trim_matches('-');
    if t.is_empty() {
        "org".into()
    } else {
        t.chars().take(40).collect()
    }
}

pub async fn orgs_for_user(state: &AppState, user_id: &str) -> ApiResult<Vec<OrgSummary>> {
    let rows = sqlx::query(
        "SELECT o.id, o.name, o.slug, m.role, o.plan FROM memberships m JOIN organizations o ON o.id = m.org_id
         WHERE m.user_id = $1 ORDER BY o.created_at ASC",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(OrgSummary {
                id: r.try_get(0)?,
                name: r.try_get(1)?,
                slug: r.try_get(2)?,
                role: r.try_get(3)?,
                plan: r.try_get(4)?,
            })
        })
        .collect::<Result<_, sqlx::Error>>()
        .map_err(Into::into)
}

/// Creates an organization with its signing key, owner membership and
/// system audit stream. Returns the new organization id.
pub async fn create_org(
    state: &AppState,
    user_id: &str,
    user_email: &str,
    name: &str,
) -> ApiResult<String> {
    let name = name.trim();
    if name.len() < 2 || name.len() > 80 {
        return Err(ApiError::BadRequest(
            "organization name must be 2-80 characters".into(),
        ));
    }
    let key = SigningKey::from_bytes(&{
        let mut b = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut b);
        b
    });
    let enc = crypto::encrypt_secret(&state.master_key, &key.to_bytes())?;
    let vk = B64.encode(key.verifying_key().to_bytes());
    let id = Uuid::new_v4().to_string();
    let base = slugify(name);
    let mut slug = base.clone();
    for _ in 0..5 {
        let taken = sqlx::query("SELECT 1 FROM organizations WHERE slug = $1")
            .bind(&slug)
            .fetch_optional(&state.db)
            .await?;
        if taken.is_none() {
            break;
        }
        slug = format!("{base}-{}", &Uuid::new_v4().to_string()[..4]);
    }
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    sqlx::query("INSERT INTO organizations (id, name, slug, plan, status, signing_key_enc, verify_key_b64, created_at) VALUES ($1,$2,$3,'free','active',$4,$5,$6)")
        .bind(&id).bind(name).bind(&slug).bind(&enc).bind(&vk).bind(now)
        .execute(&mut *tx).await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => ApiError::Conflict("organization name is taken, try another".into()),
            other => other.into(),
        })?;
    sqlx::query(
        "INSERT INTO memberships (org_id, user_id, role, created_at) VALUES ($1,$2,'owner',$3)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO streams (id, org_id, name, slug, kind, description, archived, created_at) VALUES ($1,$2,'Platform activity','platform-activity','system','Signed record of account, key, team and export actions. Maintained by the platform.',0,$3)")
        .bind(Uuid::new_v4().to_string()).bind(&id).bind(now).execute(&mut *tx).await?;
    tx.commit().await?;
    audit::log(
        state,
        &id,
        &format!("user:{user_email}"),
        "org.created",
        name,
        "",
    )
    .await;
    Ok(id)
}

async fn new_session(state: &AppState, user_id: &str) -> ApiResult<String> {
    new_session_until(state, user_id, now_ms() + SESSION_TTL_MS).await
}

async fn new_session_until(state: &AppState, user_id: &str, expires_at: i64) -> ApiResult<String> {
    let token = crypto::random_token("hss_");
    let now = now_ms();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES ($1,$2,$3,$4)",
    )
    .bind(crypto::sha256_hex(&token))
    .bind(user_id)
    .bind(now)
    .bind(expires_at)
    .execute(&state.db)
    .await?;
    Ok(token)
}

#[derive(Deserialize)]
pub struct SignupReq {
    pub email: String,
    pub password: String,
    pub name: String,
    pub org_name: String,
}

/// Hash checked when the email is unknown, so a miss costs what a hit costs.
fn dummy_hash(fast: bool) -> &'static str {
    static HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HASH.get_or_init(|| crypto::hash_password("not-a-real-password", fast).unwrap_or_default())
}

fn check_password(p: &str) -> ApiResult<()> {
    if p.len() < 10 || p.len() > 200 {
        return Err(ApiError::BadRequest(
            "password must be 10-200 characters".into(),
        ));
    }
    Ok(())
}

pub async fn signup(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<SignupReq>,
) -> ApiResult<Json<Value>> {
    if !s.cfg.signup_open {
        return Err(ApiError::Forbidden(
            "sign-up is closed on this deployment; ask your administrator for an invitation".into(),
        ));
    }
    if !s.allow(
        &format!("signup:{}", auth::client_ip(&headers)),
        10,
        3_600_000,
    ) {
        return Err(ApiError::TooManyRequests(
            "too many sign-ups from this address, try later".into(),
        ));
    }
    let email = r.email.trim().to_lowercase();
    if !valid_email(&email) {
        return Err(ApiError::BadRequest("enter a valid email address".into()));
    }
    check_password(&r.password)?;
    let name = r.name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(ApiError::BadRequest("name must be 1-100 characters".into()));
    }
    let uid = Uuid::new_v4().to_string();
    let hash = crypto::hash_password(&r.password, s.cfg.fast_password_hash)?;
    sqlx::query("INSERT INTO users (id, email, name, password_hash, created_at, last_login_at) VALUES ($1,$2,$3,$4,$5,$5)")
        .bind(&uid).bind(&email).bind(name).bind(&hash).bind(now_ms())
        .execute(&s.db).await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => ApiError::Conflict("an account with this email already exists, sign in instead".into()),
            other => other.into(),
        })?;
    let org_id = create_org(&s, &uid, &email, &r.org_name).await?;
    record_signup_lead(&s, &org_id, &email, &r.org_name, name).await;
    let token = new_session(&s, &uid).await?;
    let recovery_code = issue_recovery_code(&s, &uid).await?;
    Ok(Json(json!({
        "token": token,
        "user": { "id": uid, "email": email, "name": name },
        "orgs": orgs_for_user(&s, &uid).await?,
        "org_id": org_id,
        "recovery_code": recovery_code,
    })))
}

/// Every free sign-up is a prospect. Best effort: never fail sign-up over it.
async fn record_signup_lead(s: &AppState, org_id: &str, email: &str, company: &str, name: &str) {
    if let Err(e) = sqlx::query("INSERT INTO leads (id, org_id, email, company, message, kind, created_at) VALUES ($1,$2,$3,$4,$5,'signup',$6)")
        .bind(Uuid::new_v4().to_string())
        .bind(org_id)
        .bind(email)
        .bind(company.trim())
        .bind(format!("{name} signed up on the free plan"))
        .bind(now_ms())
        .execute(&s.db)
        .await
    {
        tracing::error!(error = %e, "could not record signup lead");
    }
}

/// A 24-hour guest pass: a real workspace with no email or password. It is
/// deleted when the time is up unless `claim` turns it into an account.
pub async fn guest(State(s): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    if !s.cfg.signup_open {
        return Err(ApiError::Forbidden(
            "guest passes are off on this deployment".into(),
        ));
    }
    if !s.allow(
        &format!("guest:{}", auth::client_ip(&headers)),
        5,
        3_600_000,
    ) {
        return Err(ApiError::TooManyRequests(
            "too many guest passes from this address, try later or create a free account".into(),
        ));
    }
    let alive: i64 = sqlx::query("SELECT COUNT(*) FROM users WHERE guest_expires_at IS NOT NULL")
        .fetch_one(&s.db)
        .await?
        .try_get(0)?;
    if alive >= MAX_GUESTS {
        return Err(ApiError::TooManyRequests(
            "all guest passes are in use right now, create a free account instead".into(),
        ));
    }
    let uid = Uuid::new_v4().to_string();
    let email = format!("guest-{}@guest.invalid", Uuid::new_v4().simple());
    let now = now_ms();
    let ends = now + GUEST_TTL_MS;
    // `!` is not a password hash, so no password can ever match it.
    sqlx::query("INSERT INTO users (id, email, name, password_hash, created_at, last_login_at, guest_expires_at) VALUES ($1,$2,'Guest','!',$3,$3,$4)")
        .bind(&uid)
        .bind(&email)
        .bind(now)
        .bind(ends)
        .execute(&s.db)
        .await?;
    let org_id = create_org(&s, &uid, &email, "Guest workspace").await?;
    let token = new_session_until(&s, &uid, ends).await?;
    Ok(Json(json!({
        "token": token,
        "user": { "id": uid, "email": email, "name": "Guest", "guest_expires_at": ends },
        "orgs": orgs_for_user(&s, &uid).await?,
        "org_id": org_id,
    })))
}

/// Turns a guest pass into a normal free account, keeping its records and keys.
pub async fn claim(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<SignupReq>,
) -> ApiResult<Json<Value>> {
    let u = auth::session_user(&s, &headers).await?;
    if u.guest_expires_at.is_none() {
        return Err(ApiError::BadRequest("you already have an account".into()));
    }
    if !s.allow(&format!("claim:{}", u.id), 20, 3_600_000) {
        return Err(ApiError::TooManyRequests(
            "too many attempts, try later".into(),
        ));
    }
    let email = r.email.trim().to_lowercase();
    if !valid_email(&email) {
        return Err(ApiError::BadRequest("enter a valid email address".into()));
    }
    check_password(&r.password)?;
    let name = r.name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(ApiError::BadRequest("name must be 1-100 characters".into()));
    }
    let org_name = r.org_name.trim();
    if org_name.len() < 2 || org_name.len() > 80 {
        return Err(ApiError::BadRequest(
            "organization name must be 2-80 characters".into(),
        ));
    }
    let hash = crypto::hash_password(&r.password, s.cfg.fast_password_hash)?;
    let org_id = orgs_for_user(&s, &u.id)
        .await?
        .into_iter()
        .next()
        .ok_or_else(ApiError::internal)?
        .id;
    let mut tx = s.db.begin().await?;
    let res = sqlx::query("UPDATE users SET email = $1, name = $2, password_hash = $3, guest_expires_at = NULL WHERE id = $4 AND guest_expires_at IS NOT NULL")
        .bind(&email)
        .bind(name)
        .bind(&hash)
        .bind(&u.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => ApiError::Conflict("an account with this email already exists, sign in instead".into()),
            other => other.into(),
        })?;
    if res.rows_affected() == 0 {
        return Err(ApiError::Unauthorized("this guest pass has ended".into()));
    }
    sqlx::query("UPDATE organizations SET name = $1 WHERE id = $2")
        .bind(org_name)
        .bind(&org_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(&u.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    record_signup_lead(&s, &org_id, &email, org_name, name).await;
    audit::log(
        &s,
        &org_id,
        &format!("user:{email}"),
        "user.guest_became_account",
        &email,
        "",
    )
    .await;
    let token = new_session(&s, &u.id).await?;
    let recovery_code = issue_recovery_code(&s, &u.id).await?;
    Ok(Json(json!({
        "token": token,
        "user": { "id": u.id, "email": email, "name": name },
        "orgs": orgs_for_user(&s, &u.id).await?,
        "org_id": org_id,
        "recovery_code": recovery_code,
    })))
}

#[derive(Deserialize)]
pub struct PasswordReq {
    #[serde(default)]
    pub password: String,
}

/// Asks a signed-in person for their password again, a few tries at a time.
async fn confirm_password(
    s: &AppState,
    u: &auth::SessionUser,
    password: &str,
    bucket: &str,
) -> ApiResult<()> {
    if !s.allow(&format!("{bucket}:{}", u.id), 5, 15 * 60_000) {
        return Err(ApiError::TooManyRequests(
            "too many attempts, wait a few minutes".into(),
        ));
    }
    let hash: String = sqlx::query("SELECT password_hash FROM users WHERE id = $1")
        .bind(&u.id)
        .fetch_one(&s.db)
        .await?
        .try_get(0)?;
    if !crypto::verify_password(password, &hash) {
        return Err(ApiError::Forbidden("incorrect password".into()));
    }
    Ok(())
}

/// Deletes the signed-in account and every organization only this person owns.
/// The password is asked again: a session left open must not be enough.
pub async fn delete_account(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<PasswordReq>,
) -> ApiResult<Json<Value>> {
    let u = auth::session_user(&s, &headers).await?;
    if u.guest_expires_at.is_none() {
        confirm_password(&s, &u, &r.password, "delete").await?;
    }
    removal::delete_account(&s, &u.id, &u.email, None).await?;
    if u.guest_expires_at.is_none() {
        crate::email::send(
            &s,
            &u.email,
            "Your HSIP account was deleted",
            "Your HSIP account and the workspaces only you owned were deleted, as you asked.",
        )
        .await;
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct LoginReq {
    pub email: String,
    pub password: String,
}

pub async fn login(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<LoginReq>,
) -> ApiResult<Json<Value>> {
    let email = r.email.trim().to_lowercase();
    let ip = auth::client_ip(&headers);
    if !s.allow(&format!("login:{email}"), 10, 15 * 60_000)
        || !s.allow(&format!("loginip:{ip}"), 60, 15 * 60_000)
    {
        tracing::warn!(ip = ?ip, "sign-in throttled");
        return Err(ApiError::TooManyRequests(
            "too many sign-in attempts, wait a few minutes".into(),
        ));
    }
    let bad = || ApiError::Unauthorized("incorrect email or password".into());
    let Some(row) = sqlx::query("SELECT id, name, password_hash FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&s.db)
        .await?
    else {
        let _ = crypto::verify_password(&r.password, dummy_hash(s.cfg.fast_password_hash));
        tracing::warn!(ip = ?ip, "sign-in failed");
        return Err(bad());
    };
    let hash: String = row.try_get(2)?;
    if !crypto::verify_password(&r.password, &hash) {
        tracing::warn!(ip = ?ip, "sign-in failed");
        return Err(bad());
    }
    let uid: String = row.try_get(0)?;
    let name: String = row.try_get(1)?;
    sqlx::query("UPDATE users SET last_login_at = $1 WHERE id = $2")
        .bind(now_ms())
        .bind(&uid)
        .execute(&s.db)
        .await?;
    let token = new_session(&s, &uid).await?;
    let orgs = orgs_for_user(&s, &uid).await?;
    for o in &orgs {
        audit::log(
            &s,
            &o.id,
            &format!("user:{email}"),
            "user.login",
            &email,
            "",
        )
        .await;
    }
    Ok(Json(
        json!({ "token": token, "user": { "id": uid, "email": email, "name": name }, "orgs": orgs }),
    ))
}

pub async fn logout(State(s): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let u = auth::session_user(&s, &headers).await?;
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
        .bind(&u.token_hash)
        .execute(&s.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn me(State(s): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let u = auth::session_user(&s, &headers).await?;
    let has_code: Option<String> = sqlx::query("SELECT recovery_hash FROM users WHERE id = $1")
        .bind(&u.id)
        .fetch_one(&s.db)
        .await?
        .try_get(0)?;
    Ok(Json(json!({
        "user": { "id": u.id, "email": u.email, "name": u.name, "guest_expires_at": u.guest_expires_at, "no_recovery_code": has_code.is_none() },
        "orgs": orgs_for_user(&s, &u.id).await?,
    })))
}

#[derive(Deserialize)]
pub struct ForgotReq {
    pub email: String,
}

/// Ask for a password reset link by email. The answer is the same whether or
/// not the address has an account, and the lookup and the email happen after
/// the answer, so neither the text nor the timing reveals who is registered.
pub async fn forgot_password(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<ForgotReq>,
) -> ApiResult<Json<Value>> {
    if s.cfg.email.is_none() {
        return Err(ApiError::BadRequest(
            "password reset by email is not switched on for this server".into(),
        ));
    }
    let email = r.email.trim().to_lowercase();
    if !valid_email(&email) {
        return Err(ApiError::BadRequest("enter a valid email address".into()));
    }
    let ip = auth::client_ip(&headers);
    if !s.allow(&format!("forgotip:{ip}"), 10, 3_600_000)
        || !s.allow(&format!("forgot:{email}"), 3, 3_600_000)
    {
        return Err(ApiError::TooManyRequests(
            "too many reset requests, try again in an hour".into(),
        ));
    }
    tokio::spawn(async move {
        if let Err(e) = send_reset_link(&s, &email).await {
            tracing::error!(error = ?e, "could not create a password reset");
        }
    });
    Ok(Json(json!({ "ok": true })))
}

async fn send_reset_link(s: &AppState, email: &str) -> ApiResult<()> {
    let now = now_ms();
    sqlx::query("DELETE FROM password_resets WHERE expires_at < $1")
        .bind(now)
        .execute(&s.db)
        .await?;
    let Some(row) = sqlx::query("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(&s.db)
        .await?
    else {
        return Ok(());
    };
    let uid: String = row.try_get(0)?;
    let token = crypto::random_token("hsr_");
    sqlx::query("INSERT INTO password_resets (token_hash, user_id, created_at, expires_at) VALUES ($1,$2,$3,$4)")
        .bind(crypto::sha256_hex(&token))
        .bind(&uid)
        .bind(now)
        .bind(now + RESET_TTL_MS)
        .execute(&s.db)
        .await?;
    // After `#` so browsers never send the token to a server or in a referrer.
    let link = format!("{}/reset-password#{token}", s.cfg.public_url);
    crate::email::send(
        s,
        email,
        "Reset your HSIP password",
        &format!("Someone asked to reset the password for this HSIP account.\n\nChoose a new password here (works once, for one hour):\n{link}\n\nIf this was not you, ignore this email. Your password has not changed."),
    )
    .await;
    Ok(())
}

/// Sets the password, ends every session and voids every reset link.
async fn change_password(
    tx: &mut sqlx::Transaction<'_, sqlx::Any>,
    uid: &str,
    hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(hash)
        .bind(uid)
        .execute(&mut **tx)
        .await?;
    for sql in [
        "DELETE FROM password_resets WHERE user_id = $1",
        "DELETE FROM sessions WHERE user_id = $1",
    ] {
        sqlx::query(sql).bind(uid).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn after_password_change(
    s: &AppState,
    uid: &str,
    email: &str,
    action: &str,
) -> ApiResult<()> {
    log_everywhere(s, uid, email, action).await?;
    crate::email::send(
        s,
        email,
        "Your HSIP password was changed",
        "The password for your HSIP account was just changed and every device was signed out.\n\nIf this was not you, reset the password again now and check who can read your email.",
    )
    .await;
    Ok(())
}

/// Records an account action in every organization the person belongs to.
async fn log_everywhere(s: &AppState, uid: &str, email: &str, action: &str) -> ApiResult<()> {
    for o in orgs_for_user(s, uid).await? {
        audit::log(s, &o.id, &format!("user:{email}"), action, email, "").await;
    }
    Ok(())
}

/// Gives the account a new recovery code, replacing any earlier one. Only its
/// hash is stored, so this is the only moment the code can be shown.
async fn issue_recovery_code(s: &AppState, uid: &str) -> ApiResult<String> {
    let code = crypto::recovery_code();
    sqlx::query("UPDATE users SET recovery_hash = $1 WHERE id = $2")
        .bind(crypto::recovery_hash(&code))
        .bind(uid)
        .execute(&s.db)
        .await?;
    Ok(code)
}

/// A signed-in person making a new recovery code. Asks for the password: a
/// session left open must not be enough to take the account over.
pub async fn new_recovery_code(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<PasswordReq>,
) -> ApiResult<Json<Value>> {
    let u = auth::session_user(&s, &headers).await?;
    u.require_account()?;
    confirm_password(&s, &u, &r.password, "recoverycode").await?;
    let code = issue_recovery_code(&s, &u.id).await?;
    log_everywhere(&s, &u.id, &u.email, "user.recovery_code_created").await?;
    Ok(Json(json!({ "recovery_code": code })))
}

#[derive(Deserialize)]
pub struct RecoverReq {
    pub email: String,
    pub code: String,
    pub password: String,
}

/// Set a new password with the recovery code, no email needed. The code works
/// once; the answer carries the next one.
pub async fn recover(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<RecoverReq>,
) -> ApiResult<Json<Value>> {
    let ip = auth::client_ip(&headers);
    if !s.allow(&format!("recover:{ip}"), 20, 3_600_000) {
        return Err(ApiError::TooManyRequests(
            "too many attempts, try again in an hour".into(),
        ));
    }
    check_password(&r.password)?;
    let email = r.email.trim().to_lowercase();
    let old = crypto::recovery_hash(&r.code);
    let bad = || ApiError::BadRequest("that email and recovery code do not match".into());
    let Some(row) = sqlx::query("SELECT id FROM users WHERE email = $1 AND recovery_hash = $2")
        .bind(&email)
        .bind(&old)
        .fetch_optional(&s.db)
        .await?
    else {
        tracing::warn!(ip = ?ip, "recovery code rejected");
        return Err(bad());
    };
    let uid: String = row.try_get(0)?;
    let hash = crypto::hash_password(&r.password, s.cfg.fast_password_hash)?;
    let next = crypto::recovery_code();
    let mut tx = s.db.begin().await?;
    // Swapping the code first makes it single use even for two requests at once.
    let used =
        sqlx::query("UPDATE users SET recovery_hash = $1 WHERE id = $2 AND recovery_hash = $3")
            .bind(crypto::recovery_hash(&next))
            .bind(&uid)
            .bind(&old)
            .execute(&mut *tx)
            .await?;
    if used.rows_affected() == 0 {
        return Err(bad());
    }
    change_password(&mut tx, &uid, &hash).await?;
    tx.commit().await?;
    after_password_change(&s, &uid, &email, "user.recovery_code_used").await?;
    Ok(Json(json!({ "ok": true, "recovery_code": next })))
}

#[derive(Deserialize)]
pub struct ResetReq {
    pub token: String,
    pub password: String,
}

/// Set a new password with an emailed link. Uses up every link the account
/// has and signs it out everywhere.
pub async fn reset_password(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<ResetReq>,
) -> ApiResult<Json<Value>> {
    let ip = auth::client_ip(&headers);
    if !s.allow(&format!("reset:{ip}"), 20, 3_600_000) {
        return Err(ApiError::TooManyRequests(
            "too many attempts, try later".into(),
        ));
    }
    check_password(&r.password)?;
    let bad = || {
        ApiError::BadRequest(
            "this reset link has expired or was already used, ask for a new one".into(),
        )
    };
    let th = crypto::sha256_hex(&r.token);
    let Some(row) = sqlx::query("SELECT u.id, u.email FROM password_resets p JOIN users u ON u.id = p.user_id WHERE p.token_hash = $1 AND p.expires_at > $2")
        .bind(&th)
        .bind(now_ms())
        .fetch_optional(&s.db)
        .await?
    else {
        tracing::warn!(ip = ?ip, "password reset link rejected");
        return Err(bad());
    };
    let (uid, email): (String, String) = (row.try_get(0)?, row.try_get(1)?);
    let hash = crypto::hash_password(&r.password, s.cfg.fast_password_hash)?;
    let mut tx = s.db.begin().await?;
    // Deleting the link first makes it single use even for two requests at once.
    let used = sqlx::query("DELETE FROM password_resets WHERE token_hash = $1")
        .bind(&th)
        .execute(&mut *tx)
        .await?;
    if used.rows_affected() == 0 {
        return Err(bad());
    }
    change_password(&mut tx, &uid, &hash).await?;
    tx.commit().await?;
    after_password_change(&s, &uid, &email, "user.password_reset").await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct CreateOrgReq {
    pub name: String,
}

/// An existing user starting a second organization.
pub async fn new_org(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<CreateOrgReq>,
) -> ApiResult<Json<Value>> {
    let u = auth::session_user(&s, &headers).await?;
    u.require_account()?;
    if !s.cfg.signup_open {
        return Err(ApiError::Forbidden(
            "creating organizations is disabled on this deployment".into(),
        ));
    }
    if !s.allow(&format!("neworg:{}", u.id), 5, 3_600_000) {
        return Err(ApiError::TooManyRequests(
            "too many organizations created, try later".into(),
        ));
    }
    let id = create_org(&s, &u.id, &u.email, &r.name).await?;
    Ok(Json(
        json!({ "org_id": id, "orgs": orgs_for_user(&s, &u.id).await? }),
    ))
}

#[derive(Deserialize)]
pub struct AcceptReq {
    pub token: String,
    pub name: Option<String>,
    pub password: String,
}

/// Public invite lookup so the console can show "Join Acme as auditor".
pub async fn invite_preview(
    State(s): State<AppState>,
    axum::extract::Path(token): axum::extract::Path<String>,
) -> ApiResult<Json<Value>> {
    let row = sqlx::query("SELECT i.email, i.role, i.expires_at, i.accepted_at, o.name FROM invites i JOIN organizations o ON o.id = i.org_id WHERE i.token_hash = $1")
        .bind(crypto::sha256_hex(&token))
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(|| ApiError::NotFound("invitation not found".into()))?;
    let exp: i64 = row.try_get(2)?;
    let accepted: Option<i64> = row.try_get(3)?;
    if accepted.is_some() || exp < now_ms() {
        return Err(ApiError::NotFound("invitation is no longer valid".into()));
    }
    let email: String = row.try_get(0)?;
    let exists = sqlx::query("SELECT 1 FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&s.db)
        .await?
        .is_some();
    Ok(Json(
        json!({ "email": email, "role": row.try_get::<String, _>(1)?, "org_name": row.try_get::<String, _>(4)?, "has_account": exists }),
    ))
}

pub async fn accept_invite(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(r): Json<AcceptReq>,
) -> ApiResult<Json<Value>> {
    if !s.allow(
        &format!("accept:{}", auth::client_ip(&headers)),
        20,
        3_600_000,
    ) {
        return Err(ApiError::TooManyRequests(
            "too many attempts, try later".into(),
        ));
    }
    let th = crypto::sha256_hex(&r.token);
    let inv = sqlx::query("SELECT id, org_id, email, role, expires_at, accepted_at FROM invites WHERE token_hash = $1")
        .bind(&th)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(|| ApiError::NotFound("invitation not found".into()))?;
    let (inv_id, org_id, email, role): (String, String, String, String) = (
        inv.try_get(0)?,
        inv.try_get(1)?,
        inv.try_get(2)?,
        inv.try_get(3)?,
    );
    let exp: i64 = inv.try_get(4)?;
    let accepted: Option<i64> = inv.try_get(5)?;
    if accepted.is_some() || exp < now_ms() {
        return Err(ApiError::NotFound("invitation is no longer valid".into()));
    }

    let existing = sqlx::query("SELECT id, name, password_hash FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&s.db)
        .await?;
    let new_account = existing.is_none();
    let (uid, name) = match existing {
        Some(u) => {
            let hash: String = u.try_get(2)?;
            if !crypto::verify_password(&r.password, &hash) {
                return Err(ApiError::Unauthorized(
                    "incorrect password for the existing account".into(),
                ));
            }
            (u.try_get::<String, _>(0)?, u.try_get::<String, _>(1)?)
        }
        None => {
            check_password(&r.password)?;
            let name = r.name.clone().unwrap_or_default();
            let name = name.trim();
            if name.is_empty() || name.len() > 100 {
                return Err(ApiError::BadRequest(
                    "name is required to create your account".into(),
                ));
            }
            let uid = Uuid::new_v4().to_string();
            let hash = crypto::hash_password(&r.password, s.cfg.fast_password_hash)?;
            sqlx::query("INSERT INTO users (id, email, name, password_hash, created_at, last_login_at) VALUES ($1,$2,$3,$4,$5,$5)")
                .bind(&uid).bind(&email).bind(name).bind(&hash).bind(now_ms()).execute(&s.db).await?;
            (uid, name.to_string())
        }
    };
    let now = now_ms();
    // Atomic claim: only one concurrent accept can flip accepted_at from NULL.
    let claimed =
        sqlx::query("UPDATE invites SET accepted_at = $1 WHERE id = $2 AND accepted_at IS NULL")
            .bind(now)
            .bind(&inv_id)
            .execute(&s.db)
            .await?;
    if claimed.rows_affected() == 0 {
        return Err(ApiError::NotFound("invitation is no longer valid".into()));
    }
    sqlx::query("INSERT INTO memberships (org_id, user_id, role, created_at) VALUES ($1,$2,$3,$4) ON CONFLICT (org_id, user_id) DO NOTHING")
        .bind(&org_id).bind(&uid).bind(&role).bind(now).execute(&s.db).await?;
    audit::log(
        &s,
        &org_id,
        &format!("user:{email}"),
        "team.invite_accepted",
        &email,
        &role,
    )
    .await;
    let token = new_session(&s, &uid).await?;
    // Someone who already had an account keeps the code they have.
    let recovery_code = if new_account {
        Some(issue_recovery_code(&s, &uid).await?)
    } else {
        None
    };
    Ok(Json(json!({
        "token": token,
        "user": { "id": uid, "email": email, "name": name },
        "orgs": orgs_for_user(&s, &uid).await?,
        "org_id": org_id,
        "recovery_code": recovery_code,
    })))
}
