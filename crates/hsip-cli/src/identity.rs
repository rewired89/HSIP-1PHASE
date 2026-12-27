use axum::{
    extract::DefaultBodyLimit,
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use jsonwebtoken::{encode, EncodingKey, Header};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::{
    net::SocketAddr,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::net::TcpListener;

static HSIP_KEY: Lazy<Vec<u8>> = Lazy::new(|| {
    let k = std::env::var("HSIP_LOCAL_JWT_KEY_HEX").unwrap_or_else(|_| {
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff".to_string()
    });
    hex::decode(k).expect("bad HSIP_LOCAL_JWT_KEY_HEX")
});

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
        .layer(DefaultBodyLimit::disable());

    let addr_str =
        std::env::var("HSIP_IDENTITY_ADDR").unwrap_or_else(|_| "127.0.0.1:9100".to_string());
    let addr: SocketAddr = addr_str.parse()?;
    println!("[IDENTITY] serving on http://{addr}  (endpoints: /status, /token, /demo)");

    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn token(Json(req): Json<TokenReq>) -> impl IntoResponse {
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
        token: sign_claims(&claims, &HSIP_KEY).unwrap(),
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
    use super::sign_claims;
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
}
