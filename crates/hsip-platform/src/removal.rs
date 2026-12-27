//! Deleting accounts and organizations, and expiring 24-hour guest passes.
//!
//! Records from every organization share Merkle batches, so a deleted record's
//! `event_hash` (a bare SHA-256, no names or labels) is kept in
//! `anchor_leaves`. Without it, inclusion proofs of other customers' records in
//! the same batch could not be built any more (`engine::load_anchor`).

use sqlx::{Any, Row, Transaction};

use crate::{
    audit,
    db::now_ms,
    errors::{ApiError, ApiResult},
    state::AppState,
};

/// Everything that belongs to one organization, apart from its proofs.
const ORG_TABLES: &[&str] = &[
    "DELETE FROM memberships WHERE org_id = $1",
    "DELETE FROM invites WHERE org_id = $1",
    "DELETE FROM api_keys WHERE org_id = $1",
    "DELETE FROM shares WHERE org_id = $1",
    "DELETE FROM mandates WHERE org_id = $1",
    "DELETE FROM evidence_exports WHERE org_id = $1",
    "DELETE FROM checkpoints WHERE org_id = $1",
    "DELETE FROM usage_monthly WHERE org_id = $1",
    "DELETE FROM leads WHERE org_id = $1",
    "DELETE FROM streams WHERE org_id = $1",
];

async fn delete_org(tx: &mut Transaction<'_, Any>, org: &str) -> Result<(), sqlx::Error> {
    // The organization goes first, so nothing new can be recorded into it.
    sqlx::query("DELETE FROM organizations WHERE id = $1")
        .bind(org)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM proofs WHERE org_id = $1 AND anchor_id IS NULL")
        .bind(org)
        .execute(&mut **tx)
        .await?;
    sqlx::query("INSERT INTO anchor_leaves (anchor_id, merkle_index, event_hash) SELECT anchor_id, merkle_index, event_hash FROM proofs WHERE org_id = $1 AND anchor_id IS NOT NULL")
        .bind(org)
        .execute(&mut **tx)
        .await?;
    // Only records whose leaf is kept: one anchored in between must not vanish.
    sqlx::query("DELETE FROM proofs WHERE org_id = $1 AND EXISTS (SELECT 1 FROM anchor_leaves l WHERE l.anchor_id = proofs.anchor_id AND l.merkle_index = proofs.merkle_index)")
        .bind(org)
        .execute(&mut **tx)
        .await?;
    for sql in ORG_TABLES {
        sqlx::query(*sql).bind(org).execute(&mut **tx).await?;
    }
    Ok(())
}

/// What happens to each organization a person leaves behind.
struct Plan {
    delete: Vec<String>,
    leave: Vec<String>,
}

async fn plan(s: &AppState, uid: &str) -> ApiResult<Plan> {
    let rows = sqlx::query(
        "SELECT o.id, o.name, o.plan, o.stripe_subscription_id, m.role,
                (SELECT COUNT(*) FROM memberships x WHERE x.org_id = o.id AND x.user_id <> m.user_id),
                (SELECT COUNT(*) FROM memberships x WHERE x.org_id = o.id AND x.user_id <> m.user_id AND x.role = 'owner')
         FROM memberships m JOIN organizations o ON o.id = m.org_id WHERE m.user_id = $1",
    )
    .bind(uid)
    .fetch_all(&s.db)
    .await?;
    let mut out = Plan {
        delete: Vec::new(),
        leave: Vec::new(),
    };
    for r in &rows {
        let (id, name, plan): (String, String, String) =
            (r.try_get(0)?, r.try_get(1)?, r.try_get(2)?);
        let subscription: Option<String> = r.try_get(3)?;
        let role: String = r.try_get(4)?;
        let (others, other_owners): (i64, i64) = (r.try_get(5)?, r.try_get(6)?);
        if role != "owner" || other_owners > 0 {
            out.leave.push(id);
        } else if others > 0 {
            return Err(ApiError::Conflict(format!(
                "other people still use \"{name}\": make someone else an owner, or remove them on the Team page, then try again"
            )));
        } else if subscription.is_some() && (plan == "team" || plan == "business") {
            return Err(ApiError::Conflict(format!(
                "\"{name}\" has a paid subscription: cancel it under Plan & usage first, so you are not charged again"
            )));
        } else {
            out.delete.push(id);
        }
    }
    Ok(out)
}

/// Deletes a person, the organizations only they own, and their memberships
/// elsewhere. With `expired_at`, only if the account is still a guest pass that
/// ran out by then (it may have become a real account a moment ago).
pub async fn delete_account(
    s: &AppState,
    uid: &str,
    email: &str,
    expired_at: Option<i64>,
) -> ApiResult<bool> {
    let p = plan(s, uid).await?;
    let mut tx = s.db.begin().await?;
    let gone = match expired_at {
        Some(t) => {
            sqlx::query("DELETE FROM users WHERE id = $1 AND guest_expires_at < $2")
                .bind(uid)
                .bind(t)
                .execute(&mut *tx)
                .await?
        }
        None => {
            sqlx::query("DELETE FROM users WHERE id = $1")
                .bind(uid)
                .execute(&mut *tx)
                .await?
        }
    };
    if gone.rows_affected() == 0 {
        return Ok(false);
    }
    for org in &p.delete {
        delete_org(&mut tx, org).await?;
    }
    for sql in [
        "DELETE FROM sessions WHERE user_id = $1",
        "DELETE FROM password_resets WHERE user_id = $1",
        "DELETE FROM memberships WHERE user_id = $1",
    ] {
        sqlx::query(sql).bind(uid).execute(&mut *tx).await?;
    }
    for sql in [
        "DELETE FROM leads WHERE email = $1",
        "DELETE FROM invites WHERE email = $1",
    ] {
        sqlx::query(sql).bind(email).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    for org in &p.delete {
        s.forget_org(org);
    }
    for org in &p.leave {
        audit::log(s, org, "platform", "member.account_deleted", uid, "").await;
    }
    Ok(true)
}

/// Removes guest passes that ran out. Returns how many.
pub async fn sweep_guests(s: &AppState) -> ApiResult<usize> {
    let now = now_ms();
    let rows = sqlx::query("SELECT id, email FROM users WHERE guest_expires_at < $1 LIMIT 200")
        .bind(now)
        .fetch_all(&s.db)
        .await?;
    let mut n = 0;
    for r in &rows {
        let (uid, email): (String, String) = (r.try_get(0)?, r.try_get(1)?);
        match delete_account(s, &uid, &email, Some(now)).await {
            Ok(true) => n += 1,
            Ok(false) => {}
            Err(e) => tracing::error!(error = ?e, "could not remove an expired guest pass"),
        }
    }
    Ok(n)
}

pub fn spawn(s: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(5 * 60));
        loop {
            tick.tick().await;
            match sweep_guests(&s).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(removed = n, "expired guest passes removed"),
                Err(e) => tracing::error!(error = ?e, "guest sweep failed"),
            }
        }
    });
}
