//! Signing in through an Authelia server, such as login.cheapmo.ch, by
//! OpenID Connect, as taf.cheapmo.ch does:
//!
//!     /login/start     to Authelia (authorization code + PKCE)
//!     /login/callback  back from it: the code, exchanged with our client
//!                      secret and the PKCE verifier, gives an access token,
//!                      whose userinfo says who signed in; then our cookie
//!     /logout          forgets our sign-in (not the one at Authelia)
//!
//! Our sign-in is a signed cookie, `name.expiry.signature` (HMAC-SHA256),
//! nothing stored. Who it is comes from Authelia's userinfo, fetched by the
//! server itself over TLS, so no ID token needs checking.
//!
//! Off unless `OIDC_CLIENT_SECRET` is set: a Scenar of one's own has no
//! accounts. Environment: `PUBLIC_URL` (https://scenar.cheapmo.ch),
//! `AUTHELIA_URL` (https://login.cheapmo.ch), `OIDC_CLIENT_ID`
//! (scenar.cheapmo.ch), `OIDC_CLIENT_SECRET`, `COOKIE_SECRET` (32 characters
//! at least).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

const COOKIE: &str = "scenar_login";
const STATE_COOKIE: &str = "scenar_state";
/// How long a sign-in lasts; then, if the session at Authelia holds, it
/// comes back without a password.
const LASTS: Duration = Duration::from_secs(7 * 86400);
/// How long a sign-in may take at Authelia.
const PENDING: Duration = Duration::from_secs(600);

pub struct Login {
    authelia: String,
    public: String,
    client_id: String,
    client_secret: String,
    key: Vec<u8>,
    /// Sign-ins under way: state → PKCE verifier, where to go back, until when.
    pending: Mutex<HashMap<String, (String, String, Instant)>>,
    http: reqwest::Client,
}

fn random() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system has randomness");
    B64.encode(bytes)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

/// A path of this site only: never `//other.site`, `/\other.site` or a full address.
fn safe_rd(rd: Option<&str>) -> String {
    match rd {
        Some(rd)
            if rd.starts_with('/') && !rd.starts_with("//") && !rd.starts_with("/\\") && !rd.contains(['\r', '\n']) =>
        {
            rd.into()
        }
        _ => "/".into(),
    }
}

fn redirect(to: &str, cookies: &[String]) -> Response {
    let mut res = (StatusCode::FOUND, [(header::LOCATION, to.to_string()), (header::CACHE_CONTROL, "no-store".into())])
        .into_response();
    for c in cookies {
        res.headers_mut().append(header::SET_COOKIE, c.parse().expect("a cookie is a header value"));
    }
    res
}

fn failed(why: &str) -> Response {
    let page = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Scenar · connexion</title>\
         <body style='font-family:system-ui;max-width:30em;margin:15vh auto;padding:0 1em'><h1>Scenar</h1><p>{why}</p>\
         <p><a href='/login/start'>Réessayer</a> · <a href='/'>Retour</a></p>"
    );
    (StatusCode::FORBIDDEN, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response()
}

impl Login {
    /// The sign-in the environment sets up, if any.
    pub fn from_env() -> Option<Login> {
        let var =
            |k: &str, default: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.into());
        let client_secret = var("OIDC_CLIENT_SECRET", "");
        if client_secret.is_empty() {
            return None;
        }
        let public = var("PUBLIC_URL", "");
        let key = var("COOKIE_SECRET", "");
        assert!(public.starts_with("https://"), "PUBLIC_URL must be the https address of this site");
        assert!(key.len() >= 32, "COOKIE_SECRET must hold 32 characters at least");
        Some(Login {
            authelia: var("AUTHELIA_URL", "https://login.cheapmo.ch").trim_end_matches('/').into(),
            public: public.trim_end_matches('/').into(),
            client_id: var("OIDC_CLIENT_ID", "scenar.cheapmo.ch"),
            client_secret,
            key: key.into_bytes(),
            pending: Mutex::new(HashMap::new()),
            http: reqwest::Client::builder().timeout(Duration::from_secs(10)).build().expect("an HTTP client"),
        })
    }

    fn mac(&self) -> Hmac<Sha256> {
        Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC takes any key")
    }

    fn signed(&self, name: &str, until: u64) -> String {
        let body = format!("{}.{until}", B64.encode(name));
        let mut mac = self.mac();
        mac.update(body.as_bytes());
        format!("{body}.{}", B64.encode(mac.finalize().into_bytes()))
    }

    /// The name of who `value`, our cookie, says signed in, if it is ours and
    /// not expired.
    fn verify(&self, value: &str) -> Option<String> {
        let (body, sig) = value.rsplit_once('.')?;
        let (name, until) = body.split_once('.')?;
        let mut mac = self.mac();
        mac.update(body.as_bytes());
        mac.verify_slice(&B64.decode(sig).ok()?).ok()?;
        (until.parse::<u64>().ok()? > now_secs()).then_some(())?;
        String::from_utf8(B64.decode(name).ok()?).ok()
    }

    /// Who sent the request, if they signed in.
    pub fn user(&self, headers: &HeaderMap) -> Option<String> {
        self.verify(&cookie(headers, COOKIE)?)
    }

    fn callback_url(&self) -> String {
        format!("{}/login/callback", self.public)
    }

    pub fn start(&self, rd: Option<&str>) -> Response {
        let (state, verifier) = (random(), random());
        let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
        {
            let mut pending = self.pending.lock().expect("not poisoned");
            let now = Instant::now();
            pending.retain(|_, p| p.2 > now);
            if pending.len() > 1000 {
                return failed("Trop de connexions en cours ; réessaie dans quelques minutes.");
            }
            pending.insert(state.clone(), (verifier, safe_rd(rd), now + PENDING));
        }
        let to = reqwest::Url::parse_with_params(
            &format!("{}/api/oidc/authorization", self.authelia),
            [
                ("response_type", "code"),
                ("client_id", &self.client_id),
                ("redirect_uri", &self.callback_url()),
                ("scope", "openid profile"),
                ("state", &state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        )
        .expect("the Authelia address is a URL");
        let secs = PENDING.as_secs();
        redirect(
            to.as_str(),
            &[format!("{STATE_COOKIE}={state}; Path=/login; HttpOnly; Secure; SameSite=Lax; Max-Age={secs}")],
        )
    }

    pub async fn callback(&self, headers: &HeaderMap, query: &HashMap<String, String>) -> Response {
        let state = query.get("state").cloned().unwrap_or_default();
        // Only in the browser that started this sign-in: a link to someone
        // else's callback must not sign in under their name whoever opens it.
        let mine = !state.is_empty() && cookie(headers, STATE_COOKIE).as_deref() == Some(state.as_str());
        let pending = if mine { self.pending.lock().expect("not poisoned").remove(&state) } else { None };
        let Some((verifier, rd, _)) = pending.filter(|p| p.2 > Instant::now()) else {
            return failed("Cette connexion a pris trop de temps ou a déjà servi.");
        };
        if query.get("error").is_some() {
            return failed("login.cheapmo.ch a refusé la connexion.");
        }
        let Some(code) = query.get("code") else { return failed("login.cheapmo.ch n'a pas répondu comme prévu.") };
        let name = match self.who(code, &verifier).await {
            Ok(name) => name,
            Err(e) => {
                eprintln!("sign-in failed: {e}");
                return failed("La connexion n'a pas abouti.");
            }
        };
        println!("signed in: {name}");
        let until = now_secs() + LASTS.as_secs();
        redirect(
            &rd,
            &[
                format!(
                    "{COOKIE}={}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={}",
                    self.signed(&name, until),
                    LASTS.as_secs()
                ),
                format!("{STATE_COOKIE}=; Path=/login; HttpOnly; Secure; SameSite=Lax; Max-Age=0"),
            ],
        )
    }

    /// Who signed in, from the code Authelia sent back.
    async fn who(&self, code: &str, verifier: &str) -> Result<String, String> {
        #[derive(serde::Deserialize)]
        struct Token {
            access_token: String,
        }
        #[derive(serde::Deserialize)]
        struct Info {
            preferred_username: Option<String>,
        }
        let redirect_uri = self.callback_url();
        let token: Token = self
            .http
            .post(format!("{}/api/oidc/token", self.authelia))
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &redirect_uri),
                ("code_verifier", verifier),
            ])
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("token: {e}"))?
            .json()
            .await
            .map_err(|e| format!("token: {e}"))?;
        let info: Info = self
            .http
            .get(format!("{}/api/oidc/userinfo", self.authelia))
            .bearer_auth(&token.access_token)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("userinfo: {e}"))?
            .json()
            .await
            .map_err(|e| format!("userinfo: {e}"))?;
        info.preferred_username.filter(|n| !n.is_empty()).ok_or_else(|| "userinfo: no preferred_username".into())
    }

    pub fn logout(&self, headers: &HeaderMap) -> Response {
        // A link from another site does not sign out.
        let from = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok());
        if from.is_some_and(|f| f != "same-origin" && f != "none") {
            return redirect("/", &[]);
        }
        redirect("/", &[format!("{COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0")])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> Login {
        Login {
            authelia: "https://login.example".into(),
            public: "https://scenar.example".into(),
            client_id: "scenar".into(),
            client_secret: "secret".into(),
            key: b"0123456789abcdef0123456789abcdef".to_vec(),
            pending: Mutex::new(HashMap::new()),
            http: reqwest::Client::new(),
        }
    }

    #[test]
    fn only_our_unexpired_cookie_names_someone() {
        let l = login();
        let good = l.signed("robin", now_secs() + 60);
        assert_eq!(l.verify(&good).as_deref(), Some("robin"));
        assert_eq!(l.verify(&l.signed("robin", now_secs() - 1)), None);
        // Another name under the same signature.
        let forged = good.replacen(&B64.encode("robin"), &B64.encode("laurent"), 1);
        assert_eq!(l.verify(&forged), None);
        assert_eq!(l.verify("robin"), None);
    }

    #[test]
    fn going_back_stays_on_this_site() {
        assert_eq!(safe_rd(Some("/k3PqZ8mWv2LxR7aT")), "/k3PqZ8mWv2LxR7aT");
        for bad in ["//evil.example", "/\\evil.example", "https://evil.example", "evil", "/a\r\nSet-Cookie: x"] {
            assert_eq!(safe_rd(Some(bad)), "/");
        }
        assert_eq!(safe_rd(None), "/");
    }

    #[test]
    fn a_callback_from_another_browser_signs_nobody_in() {
        let l = login();
        let started = l.start(None);
        let set = started.headers()[header::SET_COOKIE].to_str().unwrap();
        let state = set.split(';').next().unwrap().split_once('=').unwrap().1.to_string();
        let query = HashMap::from([("state".to_string(), state), ("code".to_string(), "c".to_string())]);
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        // No state cookie: refused, without asking Authelia anything.
        let res = rt.block_on(l.callback(&HeaderMap::new(), &query));
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
    }
}
