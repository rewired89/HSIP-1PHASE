//! Environment-driven configuration. Everything has a safe local default so
//! `cargo run -p hsip-platform` works with zero setup.

use std::path::PathBuf;

/// Outbound email through an HTTP API compatible with Resend (`POST {api_url}/emails`).
#[derive(Clone)]
pub struct EmailCfg {
    pub api_url: String,
    pub api_key: String,
    pub from: String,
}

/// Stripe Checkout subscriptions. Price ids come from the Stripe dashboard.
#[derive(Clone)]
pub struct StripeCfg {
    pub api_url: String,
    pub secret_key: String,
    pub webhook_secret: String,
    pub price_team: Option<String>,
    pub price_business: Option<String>,
}

impl std::fmt::Debug for EmailCfg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EmailCfg(..)")
    }
}
impl std::fmt::Debug for StripeCfg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StripeCfg(..)")
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: String,
    pub database_url: String,
    pub data_dir: PathBuf,
    /// Hex master key from `HSP_MASTER_KEY`; `None` means use/create the key file.
    pub master_key_hex: Option<String>,
    pub operator_key: Option<String>,
    pub public_url: String,
    pub signup_open: bool,
    /// Header a trusted proxy sets to the real client IP (Fly.io: `fly-client-ip`).
    /// `None` means use the socket peer address; `X-Forwarded-For` is never trusted.
    pub client_ip_header: Option<String>,
    pub ots_enabled: bool,
    pub anchor_interval_secs: u64,
    pub anchor_batch_trigger: i64,
    pub console_dir: Option<PathBuf>,
    pub email: Option<EmailCfg>,
    pub stripe: Option<StripeCfg>,
    /// Cheap Argon2 parameters, for tests only.
    pub fast_password_hash: bool,
}

fn env(name: &str) -> Option<String> {
    lookup(name, |n| std::env::var(n).ok())
}

/// Settings are named `HSP_...`. The easy misspelling `HSIP_...` works too, so
/// a mistyped name is not silently ignored; `HSP_...` wins when both are set.
fn lookup(name: &str, get: impl Fn(&str) -> Option<String>) -> Option<String> {
    let set = |n: &str| get(n).filter(|v| !v.trim().is_empty());
    set(name).or_else(|| set(&format!("HSIP_{}", name.strip_prefix("HSP_")?)))
}

pub const MIN_OPERATOR_KEY_LEN: usize = 24;

/// A key that is too short turns the operator console off instead of stopping
/// the server for every customer.
fn operator_key(raw: Option<String>) -> Option<String> {
    raw.map(|k| k.trim().to_string())
        .filter(|k| k.len() >= MIN_OPERATOR_KEY_LEN)
}

fn flag(name: &str, default: bool) -> bool {
    match env(name).as_deref() {
        Some("1" | "true" | "yes" | "on") => true,
        Some("0" | "false" | "no" | "off") => false,
        _ => default,
    }
}

impl Config {
    pub fn from_env() -> Self {
        let data_dir = PathBuf::from(env("HSP_DATA_DIR").unwrap_or_else(|| "./data".into()));
        let bind = match (env("HSP_BIND"), env("PORT")) {
            (Some(b), _) => b,
            (None, Some(p)) => format!("0.0.0.0:{p}"),
            (None, None) => "127.0.0.1:8080".into(),
        };
        let database_url = env("DATABASE_URL")
            .unwrap_or_else(|| crate::db::sqlite_file_url(&data_dir.join("platform.db")));
        let public_url = env("HSP_PUBLIC_URL")
            .unwrap_or_else(|| format!("http://{}", bind.replace("0.0.0.0", "127.0.0.1")))
            .trim_end_matches('/')
            .to_string();
        Self {
            bind,
            database_url,
            data_dir,
            master_key_hex: env("HSP_MASTER_KEY"),
            operator_key: operator_key(env("HSP_OPERATOR_KEY")),
            public_url,
            signup_open: flag("HSP_SIGNUP", true),
            client_ip_header: env("HSP_CLIENT_IP_HEADER").map(|h| h.trim().to_ascii_lowercase()),
            ots_enabled: flag("HSP_OTS", false),
            anchor_interval_secs: env("HSP_ANCHOR_INTERVAL_SECS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(60),
            anchor_batch_trigger: env("HSP_ANCHOR_BATCH")
                .and_then(|v| v.parse().ok())
                .unwrap_or(500),
            console_dir: env("HSP_CONSOLE_DIR").map(PathBuf::from),
            email: match (env("HSP_EMAIL_API_KEY"), env("HSP_EMAIL_FROM")) {
                (Some(api_key), Some(from)) => Some(EmailCfg {
                    api_url: env("HSP_EMAIL_API_URL")
                        .unwrap_or_else(|| "https://api.resend.com".into())
                        .trim_end_matches('/')
                        .to_string(),
                    api_key,
                    from,
                }),
                _ => None,
            },
            stripe: match (
                env("HSP_STRIPE_SECRET_KEY"),
                env("HSP_STRIPE_WEBHOOK_SECRET"),
            ) {
                (Some(secret_key), Some(webhook_secret)) => Some(StripeCfg {
                    api_url: env("HSP_STRIPE_API_URL")
                        .unwrap_or_else(|| "https://api.stripe.com".into())
                        .trim_end_matches('/')
                        .to_string(),
                    secret_key,
                    webhook_secret,
                    price_team: env("HSP_STRIPE_PRICE_TEAM"),
                    price_business: env("HSP_STRIPE_PRICE_BUSINESS"),
                }),
                _ => None,
            },
            fast_password_hash: flag("HSP_FAST_PASSWORD_HASH", false),
        }
    }

    /// In-memory defaults for the integration tests.
    pub fn for_tests() -> Self {
        Self {
            bind: "127.0.0.1:0".into(),
            database_url: "sqlite::memory:".into(),
            data_dir: PathBuf::from("./data-test"),
            master_key_hex: Some("11".repeat(32)),
            operator_key: Some("operator-key-for-tests-0123456789".into()),
            public_url: "http://localhost:8080".into(),
            signup_open: true,
            client_ip_header: None,
            ots_enabled: false,
            anchor_interval_secs: 3600,
            anchor_batch_trigger: 500,
            console_dir: None,
            email: None,
            stripe: None,
            fast_password_hash: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsip_spelling_works_and_hsp_wins() {
        let vars = |n: &str| match n {
            "HSIP_OTS" => Some("1".to_string()),
            "HSP_BIND" => Some("a".to_string()),
            "HSIP_BIND" => Some("b".to_string()),
            "HSP_SIGNUP" => Some("  ".to_string()),
            _ => None,
        };
        assert_eq!(lookup("HSP_OTS", vars).as_deref(), Some("1"));
        assert_eq!(lookup("HSP_BIND", vars).as_deref(), Some("a"));
        assert_eq!(lookup("HSP_SIGNUP", vars), None);
        assert_eq!(lookup("PORT", vars), None);
    }

    #[test]
    fn short_operator_key_disables_the_console() {
        assert_eq!(operator_key(Some("too-short".into())), None);
        assert_eq!(operator_key(None), None);
        let k = "k".repeat(MIN_OPERATOR_KEY_LEN);
        assert_eq!(operator_key(Some(format!(" {k}\n"))), Some(k));
    }
}
