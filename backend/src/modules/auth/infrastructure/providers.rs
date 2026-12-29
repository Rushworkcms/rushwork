//! Asks Google, Microsoft or GitHub who somebody is. What that opens here is decided elsewhere.
//! The addresses are fixed. Nothing that a browser or a provider sends can change where the server connects to.

use std::time::Duration;

use aws_lc_rs::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, RequestBuilder, header};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use crate::{config::ProviderSettings, modules::auth::domain::provider::Provider};

/// Less than the 15 seconds of a whole request, for all steps together.
const PATIENCE: Duration = Duration::from_secs(4);
const LONGEST: usize = 256 * 1024;
/// Clocks may differ by this many seconds.
const DRIFT: i64 = 60;

/// Microsoft writes the ID of the organization here.
const TENANT: &str = "{tenantid}";

pub struct Providers {
    pub client: Client,
    pub list: Vec<Connection>,
}

pub struct Connection {
    pub provider: Provider,
    pub client_id: String,
    pub client_secret: SecretString,
    pub authorize: Url,
    pub token: Url,
    pub scope: &'static str,
    pub proof: Proof,
}

/// How the provider says who it is.
pub enum Proof {
    /// OpenID Connect: a signed statement.
    IdToken { keys: Url, issuer: String },
    /// GitHub has no such statement for people. It answers a question with the token instead.
    Github { user: Url },
}

/// Where the browser comes back to, and the three values that tie the trip to it.
pub struct Trip<'a> {
    pub back: &'a str,
    pub state: &'a str,
    pub nonce: &'a str,
    pub verifier: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Identity {
    pub issuer: String,
    pub subject: String,
    pub label: String,
}

impl Providers {
    pub fn new(settings: &[ProviderSettings]) -> anyhow::Result<Self> {
        Ok(Self {
            client: Client::builder()
                .https_only(true)
                .timeout(PATIENCE)
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("Rushwork")
                .build()?,
            list: settings
                .iter()
                .map(Connection::new)
                .collect::<Result<_, _>>()?,
        })
    }

    pub fn find(&self, provider: Provider) -> Option<&Connection> {
        self.list.iter().find(|one| one.provider == provider)
    }

    /// `None` when the provider does not answer, or when any part of its answer is not right.
    pub async fn who(&self, at: &Connection, code: &str, trip: &Trip<'_>) -> Option<Identity> {
        #[derive(Deserialize)]
        struct Tokens {
            access_token: Option<String>,
            id_token: Option<String>,
        }
        let body = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("grant_type", "authorization_code")
            .append_pair("code", code)
            .append_pair("redirect_uri", trip.back)
            .append_pair("client_id", &at.client_id)
            .append_pair("client_secret", at.client_secret.expose_secret())
            .append_pair("code_verifier", trip.verifier)
            .finish();
        let request = self
            .client
            .post(at.token.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body);
        let tokens: Tokens = read(at.provider, "token", request).await?;
        let who = match &at.proof {
            Proof::IdToken { keys, issuer } => {
                let request = self.client.get(keys.clone());
                let keys: Keys = read(at.provider, "keys", request).await?;
                let now = OffsetDateTime::now_utc().unix_timestamp();
                let token = tokens.id_token?;
                check(&token, &keys, issuer, &at.client_id, trip.nonce, now)
            }
            Proof::Github { user } => {
                #[derive(Deserialize)]
                struct User {
                    id: u64,
                    login: String,
                }
                let request = self
                    .client
                    .get(user.clone())
                    .bearer_auth(tokens.access_token?);
                let user: User = read(at.provider, "user", request).await?;
                Some(Identity {
                    issuer: "https://github.com".into(),
                    subject: user.id.to_string(),
                    label: user.login,
                })
            }
        };
        if who.is_none() {
            tracing::warn!(provider = at.provider.key(), "An identity was not accepted");
        }
        who
    }
}

/// Logs what went wrong, never the address with a code or what was answered.
async fn read<T: DeserializeOwned>(
    provider: Provider,
    step: &'static str,
    request: RequestBuilder,
) -> Option<T> {
    let answer = async {
        let mut answer = request
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| "no answer")?;
        if !answer.status().is_success() {
            return Err("refused");
        }
        let mut body = Vec::new();
        while let Some(part) = answer.chunk().await.map_err(|_| "no answer")? {
            if body.len() + part.len() > LONGEST {
                return Err("too long");
            }
            body.extend_from_slice(&part);
        }
        serde_json::from_slice(&body).map_err(|_| "not understood")
    };
    match answer.await {
        Ok(found) => Some(found),
        Err(problem) => {
            tracing::warn!(
                provider = provider.key(),
                step,
                problem,
                "A provider failed"
            );
            None
        }
    }
}

impl Connection {
    pub fn new(settings: &ProviderSettings) -> Result<Self, url::ParseError> {
        let (authorize, token, scope, proof) = match settings.provider {
            Provider::Google => (
                Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?,
                Url::parse("https://oauth2.googleapis.com/token")?,
                "openid email",
                Proof::IdToken {
                    keys: Url::parse("https://www.googleapis.com/oauth2/v3/certs")?,
                    issuer: "https://accounts.google.com".into(),
                },
            ),
            Provider::Microsoft => {
                let at = Url::parse("https://login.microsoftonline.com/")?
                    .join(&format!("{}/", settings.tenant))?;
                // Only an ID names one organization. The words stand for several.
                let organization = Uuid::parse_str(&settings.tenant)
                    .map_or_else(|_| TENANT.to_owned(), |id| id.to_string());
                (
                    at.join("oauth2/v2.0/authorize")?,
                    at.join("oauth2/v2.0/token")?,
                    "openid profile",
                    Proof::IdToken {
                        keys: at.join("discovery/v2.0/keys")?,
                        issuer: format!("https://login.microsoftonline.com/{organization}/v2.0"),
                    },
                )
            }
            // Without a scope, GitHub shows only what everyone can see.
            Provider::Github => (
                Url::parse("https://github.com/login/oauth/authorize")?,
                Url::parse("https://github.com/login/oauth/access_token")?,
                "",
                Proof::Github {
                    user: Url::parse("https://api.github.com/user")?,
                },
            ),
        };
        Ok(Self {
            provider: settings.provider,
            client_id: settings.client_id.clone(),
            client_secret: settings.client_secret.clone(),
            authorize,
            token,
            scope,
            proof,
        })
    }

    /// The page of the provider that the browser opens.
    pub fn address(&self, trip: &Trip<'_>) -> Url {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(trip.verifier));
        let mut url = self.authorize.clone();
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.client_id)
            .append_pair("redirect_uri", trip.back)
            .append_pair("scope", self.scope)
            .append_pair("state", trip.state)
            .append_pair("nonce", trip.nonce)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            // Otherwise a browser that several people use silently takes the account of the last one.
            .append_pair("prompt", "select_account");
        url
    }
}

#[derive(Deserialize)]
struct Keys {
    keys: Vec<Key>,
}

#[derive(Deserialize)]
struct Key {
    kid: Option<String>,
    kty: String,
    n: Option<String>,
    e: Option<String>,
    /// Microsoft says which organizations a key may speak for.
    issuer: Option<String>,
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    kid: String,
    crit: Option<Value>,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    sub: String,
    aud: Audience,
    azp: Option<String>,
    exp: i64,
    iat: i64,
    nonce: Option<String>,
    tid: Option<Uuid>,
    email: Option<String>,
    preferred_username: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Several(Vec<String>),
}

/// Checks an ID token as OpenID Connect Core 3.1.3.7 asks. The kind of signature is fixed here,
/// so a token cannot choose a weaker one.
fn check(
    token: &str,
    keys: &Keys,
    issuer: &str,
    client_id: &str,
    nonce: &str,
    now: i64,
) -> Option<Identity> {
    let (signed, signature) = token.rsplit_once('.')?;
    let (head, body) = signed.split_once('.')?;
    let decode = |text: &str| URL_SAFE_NO_PAD.decode(text).ok();

    let head: Header = serde_json::from_slice(&decode(head)?).ok()?;
    if head.alg != "RS256" || head.crit.is_some() {
        return None;
    }
    let key = keys
        .keys
        .iter()
        .find(|key| key.kid.as_deref() == Some(&head.kid) && key.kty == "RSA")?;
    let public = RsaPublicKeyComponents {
        n: decode(key.n.as_deref()?)?,
        e: decode(key.e.as_deref()?)?,
    };
    let right = public.verify(
        &RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &decode(signature)?,
    );
    right.ok()?;

    // Nothing from the body was looked at before this line.
    let claims: Claims = serde_json::from_slice(&decode(body)?).ok()?;
    let of_organization = |text: &str| match claims.tid {
        Some(tenant) => text.replace(TENANT, &tenant.to_string()),
        None => text.to_owned(),
    };
    let for_us = match &claims.aud {
        Audience::One(one) => one == client_id,
        Audience::Several(all) => matches!(all.as_slice(), [one] if one == client_id),
    };
    let right = claims.iss == of_organization(issuer)
        && key
            .issuer
            .as_deref()
            .is_none_or(|allowed| of_organization(allowed) == claims.iss)
        && for_us
        && claims.azp.as_deref().is_none_or(|azp| azp == client_id)
        && claims.nonce.as_deref() == Some(nonce)
        && claims.exp > now - DRIFT
        && claims.iat < now + DRIFT;
    right.then(|| Identity {
        label: claims
            .email
            .or(claims.preferred_username)
            .unwrap_or_default(),
        issuer: claims.iss,
        subject: claims.sub,
    })
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::{
        encoding::AsDer as _,
        rand::SystemRandom,
        rsa::KeySize,
        signature::{KeyPair as _, RSA_PKCS1_SHA256, RsaKeyPair},
    };
    use serde_json::json;

    use super::*;

    const NOW: i64 = 1_798_500_000;
    const TENANT_ID: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

    fn encode(bytes: impl AsRef<[u8]>) -> String {
        URL_SAFE_NO_PAD.encode(bytes)
    }

    fn sign(pair: &RsaKeyPair, head: &Value, body: &Value) -> String {
        let text = format!("{}.{}", encode(head.to_string()), encode(body.to_string()));
        let mut signature = vec![0; pair.public_modulus_len()];
        pair.sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            text.as_bytes(),
            &mut signature,
        )
        .unwrap();
        format!("{text}.{}", encode(signature))
    }

    fn public(pair: &RsaKeyPair, issuer: Option<&str>) -> Keys {
        let key = pair.public_key();
        assert!(!key.as_der().unwrap().as_ref().is_empty());
        Keys {
            keys: vec![Key {
                kid: Some("one".into()),
                kty: "RSA".into(),
                n: Some(encode(key.modulus().big_endian_without_leading_zero())),
                e: Some(encode(key.exponent().big_endian_without_leading_zero())),
                issuer: issuer.map(Into::into),
            }],
        }
    }

    fn with(base: &Value, name: &str, value: Value) -> Value {
        let mut changed = base.clone();
        changed[name] = value;
        changed
    }

    #[test]
    fn only_a_right_statement_counts() {
        let pair = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
        let other = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
        let keys = public(&pair, None);
        let head = json!({ "alg": "RS256", "kid": "one", "typ": "JWT" });
        let body = json!({
            "iss": "https://accounts.google.com", "sub": "1234", "aud": "us", "azp": "us",
            "exp": NOW + 3600, "iat": NOW, "nonce": "n", "email": "you@example.com", "email_verified": true,
        });
        let ask = |token: &str| check(token, &keys, "https://accounts.google.com", "us", "n", NOW);

        let right = Identity {
            issuer: "https://accounts.google.com".into(),
            subject: "1234".into(),
            label: "you@example.com".into(),
        };
        let token = sign(&pair, &head, &body);
        assert_eq!(ask(&token), Some(right));
        assert!(ask(&sign(&pair, &head, &with(&body, "aud", json!(["us"])))).is_some());

        for (name, value) in [
            ("iss", json!("https://evil.example.com")),
            ("aud", json!("them")),
            ("aud", json!(["us", "them"])),
            ("aud", json!([])),
            ("azp", json!("them")),
            ("nonce", json!("other")),
            ("nonce", Value::Null),
            ("exp", json!(NOW - 61)),
            ("iat", json!(NOW + 61)),
            ("sub", Value::Null),
        ] {
            let token = sign(&pair, &head, &with(&body, name, value.clone()));
            assert_eq!(ask(&token), None, "{name} {value}");
        }

        for (name, value) in [
            ("alg", json!("none")),
            ("alg", json!("HS256")),
            ("alg", json!("RS512")),
            ("kid", json!("two")),
            ("crit", json!(["exp"])),
        ] {
            let token = sign(&pair, &with(&head, name, value.clone()), &body);
            assert_eq!(ask(&token), None, "{name} {value}");
        }

        assert_eq!(ask(&sign(&other, &head, &body)), None, "another key");
        let (signed, signature) = token.rsplit_once('.').unwrap();
        assert_eq!(ask(&format!("{signed}.")), None, "no signature");
        assert_eq!(ask(signed), None);
        let changed = format!(
            "{}.{}.{signature}",
            encode(head.to_string()),
            encode(with(&body, "sub", json!("1")).to_string())
        );
        assert_eq!(ask(&changed), None, "a changed body");
        for text in ["", ".", "..", "a.b.c", "..."] {
            assert_eq!(ask(text), None, "{text}");
        }
    }

    #[test]
    fn a_key_of_microsoft_speaks_only_for_its_organizations() {
        let pair = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
        let any = format!("https://login.microsoftonline.com/{TENANT}/v2.0");
        let real = any.replace(TENANT, TENANT_ID);
        let head = json!({ "alg": "RS256", "kid": "one" });
        let body = json!({
            "iss": real, "sub": "1234", "aud": "us", "tid": TENANT_ID,
            "exp": NOW + 3600, "iat": NOW, "nonce": "n", "preferred_username": "you@example.com",
        });
        let ask = |body: &Value, issuer: &str, of_key: &str| {
            let keys = public(&pair, Some(of_key));
            check(&sign(&pair, &head, body), &keys, issuer, "us", "n", NOW)
        };
        assert_eq!(ask(&body, &any, &any).unwrap().issuer, real);
        assert!(ask(&body, &real, &any).is_some(), "one organization");

        let foreign = "00000000-0000-4000-8000-000000000001";
        let elsewhere = any.replace(TENANT, foreign);
        assert_eq!(ask(&body, &elsewhere, &any), None);
        assert_eq!(ask(&body, &any, &elsewhere), None);
        assert_eq!(ask(&with(&body, "tid", json!(foreign)), &any, &any), None);
        assert_eq!(ask(&with(&body, "tid", Value::Null), &any, &any), None);
    }
}
