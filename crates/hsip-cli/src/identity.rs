use anyhow::Context;
use axum::{
    extract::{DefaultBodyLimit, State},
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use jsonwebtoken::{encode, EncodingKey, Header};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    net::SocketAddr,
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::net::TcpListener;

const KEY_LEN: usize = 32;

/// The key older versions shipped in the source. Public, so never accepted.
const OLD_PUBLIC_KEY_HEX: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// Token signing key: `HSIP_LOCAL_JWT_KEY_HEX` if set, otherwise this machine's
/// own random key in `~/.hsip/identity_token.key`, created on first use.
fn load_token_key() -> anyhow::Result<Vec<u8>> {
    if let Ok(k) = std::env::var("HSIP_LOCAL_JWT_KEY_HEX") {
        return parse_key(&k).context("HSIP_LOCAL_JWT_KEY_HEX");
    }
    let home = dirs::home_dir().context("cannot resolve home directory")?;
    let path = home.join(".hsip").join("identity_token.key");
    load_or_create_key(&path).with_context(|| path.display().to_string())
}

fn parse_key(hex_key: &str) -> anyhow::Result<Vec<u8>> {
    let key = hex::decode(hex_key.trim())?;
    anyhow::ensure!(
        key.len() >= KEY_LEN,
        "key must be at least {KEY_LEN} bytes (64 hex characters)"
    );
    anyhow::ensure!(
        hex::encode(&key) != OLD_PUBLIC_KEY_HEX,
        "this is the old public demo key; remove it to use a random one"
    );
    Ok(key)
}

fn load_or_create_key(path: &Path) -> anyhow::Result<Vec<u8>> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options.open(path) {
        Ok(mut file) => {
            let mut key = vec![0u8; KEY_LEN];
            rand::rngs::OsRng.fill_bytes(&mut key);
            file.write_all(hex::encode(&key).as_bytes())?;
            Ok(key)
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => parse_key(&fs::read_to_string(path)?),
        Err(e) => Err(e.into()),
    }
}

#[derive(Serialize)]
struct Status {
    ok: bool,
    version: &'static str,
}

#[derive(Deserialize)]
struct TokenReq {
    aud: Option<String>,
}

#[derive(Serialize)]
struct TokenResp {
    token: String,
}

pub async fn run_identity_broker() -> anyhow::Result<()> {
    let key: Arc<Vec<u8>> = Arc::new(load_token_key()?);
    let app = Router::new()
        .route(
            "/status",
            get(|| async {
                Json(Status {
                    ok: true,
                    version: "0.2.0-mvp",
                })
            }),
        )
        .route("/token", post(token))
        .route("/demo", get(demo))
        .layer(DefaultBodyLimit::disable())
        .with_state(key);

    let addr_str =
        std::env::var("HSIP_IDENTITY_ADDR").unwrap_or_else(|_| "127.0.0.1:9100".to_string());
    let addr: SocketAddr = addr_str.parse()?;
    println!("[IDENTITY] serving on http://{addr}  (endpoints: /status, /token, /demo)");

    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn token(State(key): State<Arc<Vec<u8>>>, Json(req): Json<TokenReq>) -> impl IntoResponse {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let exp = now + 5 * 60;
    let claims = serde_json::json!({
        "iss": "hsip://local",
        "sub": "hsip:demo",
        "iat": now,
        "exp": exp,
        "aud": req.aud.unwrap_or_else(|| "http://localhost".into())
    });

    Json(TokenResp {
        token: sign_claims(&claims, &key).unwrap(),
    })
}

/// HS256 (HMAC-SHA256) token over `claims`.
fn sign_claims(
    claims: &serde_json::Value,
    key: &[u8],
) -> Result<String, jsonwebtoken::errors::Error> {
    encode(&Header::default(), claims, &EncodingKey::from_secret(key))
}

async fn demo() -> impl IntoResponse {
    Html(
        r#"<!doctype html><meta charset="utf-8" />
<title>HSIP Demo Login</title>
<style>body{font:16px system-ui;margin:40px} .card{max-width:520px;padding:20px;border:1px solid #ddd;border-radius:12px;box-shadow:0 6px 20px rgba(0,0,0,.06)}</style>
<div class="card">
  <h2>Login with HSIP (prototype)</h2>
  <p>No username or password. We request a short-lived local token.</p>
  <button id="btn">Sign in with HSIP</button>
  <pre id="out" style="margin-top:16px;white-space:pre-wrap"></pre>
</div>
<script>
const out = document.getElementById('out');
document.getElementById('btn').onclick = async () => {
  try {
    const r = await fetch('/token', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({aud: location.origin})});
    if (!r.ok) { out.textContent = 'HSIP token error.'; return; }
    const { token } = await r.json();
    out.textContent = 'Login success. Token (truncated):\\n' + token.slice(0, 80) + '...';
  } catch (e) {
    out.textContent = 'HSIP local service not running.';
  }
};
</script>
"#,
    )
}

#[cfg(test)]
mod tests {
    use super::{load_or_create_key, parse_key, sign_claims, KEY_LEN, OLD_PUBLIC_KEY_HEX};
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    /// Checked with plain HMAC-SHA256, independently of the JWT library.
    #[test]
    fn token_is_hs256_over_the_claims() {
        let claims = serde_json::json!({"iss": "hsip://local", "exp": 1});
        let token = sign_claims(&claims, b"test-key").unwrap();
        let (signed, sig) = token.rsplit_once('.').unwrap();
        let sig = URL_SAFE_NO_PAD.decode(sig).unwrap();
        let verify = |key: &[u8]| {
            let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
            mac.update(signed.as_bytes());
            mac.verify_slice(&sig).is_ok()
        };
        assert!(verify(b"test-key"));
        assert!(!verify(b"other-key"));

        let part = |i: usize| -> serde_json::Value {
            let b = URL_SAFE_NO_PAD
                .decode(token.split('.').nth(i).unwrap())
                .unwrap();
            serde_json::from_slice(&b).unwrap()
        };
        assert_eq!(part(0)["alg"], "HS256");
        assert_eq!(part(1), claims);
    }

    #[test]
    fn each_machine_gets_its_own_key_and_keeps_it() {
        let dir = std::env::temp_dir().join(format!("hsip-key-{:x}", rand::random::<u64>()));
        let (a, b) = (dir.join("a/token.key"), dir.join("b/token.key"));
        let key = load_or_create_key(&a).unwrap();
        assert_eq!(key.len(), KEY_LEN);
        assert_eq!(load_or_create_key(&a).unwrap(), key, "reused on restart");
        assert_ne!(load_or_create_key(&b).unwrap(), key, "different elsewhere");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&a).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::write(&a, "").unwrap();
        assert!(
            load_or_create_key(&a).is_err(),
            "a damaged key file is refused"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn weak_and_public_keys_are_refused() {
        assert!(parse_key(OLD_PUBLIC_KEY_HEX).is_err());
        assert!(parse_key(&OLD_PUBLIC_KEY_HEX.to_uppercase()).is_err());
        assert!(parse_key("aabb").is_err());
        assert!(parse_key("not hex").is_err());
        assert!(parse_key(&"ab".repeat(KEY_LEN)).is_ok());
    }
}
