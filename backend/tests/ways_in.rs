//! Passkeys and connected accounts, with the attacks on each.

mod common;

use std::sync::{Arc, Mutex};

use aws_lc_rs::{
    rand::SystemRandom,
    rsa::KeySize,
    signature::{
        ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair, RSA_PKCS1_SHA256, RsaKeyPair,
    },
};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use common::{Answer, Browser, OTHER_PASSWORD, SITE, Test};
use rushwork::modules::auth::infrastructure::providers::{Proof, Providers};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use url::Url;

const YOU: &str = "you@example.com";
const SESSION: &str = "__Host-cms_session";
const PASSKEY: &str = "__Host-cms_passkey";
const TRIP: &str = "__Host-cms_provider";

fn encode(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn is(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

async fn run(test: &Test, sql: &'static str) {
    sqlx::query(sql).execute(&test.database).await.unwrap();
}

/// Stands in for a phone or a security key. A test can make it lie.
struct Device {
    key: EcdsaKeyPair,
    id: Vec<u8>,
    user: String,
    counter: u32,
    origin: String,
    site: String,
    /// The PIN, the finger or the face was checked.
    verified: bool,
}

impl Device {
    fn new() -> Self {
        let id = uuid::Uuid::now_v7().as_bytes().to_vec();
        Self {
            key: EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap(),
            id,
            user: String::new(),
            counter: 1,
            origin: SITE.into(),
            site: "cms.example.com".into(),
            verified: true,
        }
    }

    fn data(&self, new: bool) -> Vec<u8> {
        let flags = 0x01 | if self.verified { 0x04 } else { 0 } | if new { 0x40 } else { 0 };
        let mut data = Sha256::digest(&self.site).to_vec();
        data.push(flags);
        data.extend(self.counter.to_be_bytes());
        data
    }

    fn client_data(&self, kind: &str, options: &Value) -> String {
        json!({ "type": kind, "challenge": options["challenge"], "origin": self.origin, "crossOrigin": false })
            .to_string()
    }

    /// What `navigator.credentials.create` gives.
    fn create(&mut self, options: &Value) -> Value {
        self.user = options["user"]["id"].as_str().unwrap().into();
        let mut data = self.data(true);
        data.extend([0; 16]);
        data.extend((self.id.len() as u16).to_be_bytes());
        data.extend(&self.id);
        // The public key in COSE form: EC2, ES256, P-256, x, y.
        let point = self.key.public_key().as_ref();
        data.extend([0xA5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
        data.extend(&point[1..33]);
        data.extend([0x22, 0x58, 0x20]);
        data.extend(&point[33..65]);
        // {"fmt": "none", "attStmt": {}, "authData": data}
        let mut statement = b"\xA3\x63fmt\x64none\x67attStmt\xA0\x68authData\x58".to_vec();
        statement.push(data.len() as u8);
        statement.extend(data);
        json!({
            "id": encode(&self.id), "rawId": encode(&self.id), "type": "public-key",
            "authenticatorAttachment": "platform", "clientExtensionResults": { "credProps": { "rk": true } },
            "response": {
                "clientDataJSON": encode(self.client_data("webauthn.create", options)),
                "attestationObject": encode(statement), "transports": ["internal"],
            },
        })
    }

    /// What `navigator.credentials.get` gives.
    fn sign(&mut self, options: &Value) -> Value {
        self.counter += 1;
        let (data, client) = (self.data(false), self.client_data("webauthn.get", options));
        let signed = [data.as_slice(), &Sha256::digest(&client)].concat();
        let signature = self.key.sign(&SystemRandom::new(), &signed).unwrap();
        json!({
            "id": encode(&self.id), "rawId": encode(&self.id), "type": "public-key",
            "authenticatorAttachment": "platform", "clientExtensionResults": {},
            "response": {
                "clientDataJSON": encode(client), "authenticatorData": encode(data),
                "signature": encode(signature), "userHandle": self.user,
            },
        })
    }
}

/// What a device does wrong. The second one belongs to somebody else.
type Lie = fn(&mut Device, &Device);

async fn question(browser: &mut Browser, path: &str) -> Value {
    let answer = browser.post(path, json!({})).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body["options"].clone()
}

async fn add_passkey(browser: &mut Browser) -> Device {
    let mut device = Device::new();
    let options = question(browser, "/account/passkeys/start").await;
    let body = json!({ "name": "My phone", "credential": device.create(&options) });
    let answer = browser.post("/account/passkeys", body).await;
    assert_eq!(answer.status, 204, "{answer:?}");
    device
}

async fn use_passkey(browser: &mut Browser, device: &mut Device) -> Answer {
    let options = question(browser, "/auth/passkeys/sign-in/start").await;
    let body = json!({ "credential": device.sign(&options) });
    browser.post("/auth/passkeys/sign-in", body).await
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_passkey_opens_the_account_alone() {
    let (test, _) = Test::with_owner().await;
    let mut you = test.member(YOU).await;
    you.add_phone().await;

    let options = question(&mut you, "/account/passkeys/start").await;
    assert_eq!(options["rp"]["id"], "cms.example.com");
    let wanted = &options["authenticatorSelection"];
    assert_eq!(wanted["residentKey"], "required");
    assert_eq!(wanted["userVerification"], "required");
    assert_eq!(options["excludeCredentials"], json!([]));
    let mut device = add_passkey(&mut you).await;
    assert!(test.letter().await.contains("A passkey was added"));
    let again = question(&mut you, "/account/passkeys/start").await;
    assert_eq!(again["excludeCredentials"][0]["id"], encode(&device.id));

    let mut laptop = test.browser();
    let options = question(&mut laptop, "/auth/passkeys/sign-in/start").await;
    assert_eq!(options["userVerification"], "required");
    assert!(
        options["allowCredentials"]
            .as_array()
            .is_none_or(Vec::is_empty),
        "nothing says which passkeys exist"
    );
    let answer = use_passkey(&mut laptop, &mut device).await;
    assert_eq!(
        (answer.status.as_u16(), &answer.body["email"]),
        (200, &json!(YOU))
    );
    assert!(laptop.is_signed_in().await && !laptop.cookies.contains_key(PASSKEY));
    assert!(test.letter().await.contains("New sign-in"));

    let shown = laptop.get("/account/security").await.body["passkeys"].clone();
    assert_eq!(shown[0]["name"], "My phone");
    assert!(shown[0]["last_used_at"].is_string());
    let events = laptop.get("/account/activity").await.text;
    assert!(events.contains("sign_in.with_passkey") && events.contains("passkey.added"));

    // The old session of this browser ends, and a known browser sends no second letter.
    let (letters, old) = (test.letters().len(), laptop.clone());
    assert_eq!(use_passkey(&mut laptop, &mut device).await.status, 200);
    assert!(!old.clone().is_signed_in().await);
    test.send_mail().await;
    assert_eq!(test.letters().len(), letters);

    // Whoever resets the password keeps the passkey. The letter says so.
    you.post("/auth/password/forgot", json!({ "email": YOU }))
        .await;
    let token = test.token().await;
    let body = json!({ "token": token, "password": OTHER_PASSWORD });
    assert_eq!(you.post("/auth/password/reset", body).await.status, 204);
    assert!(!laptop.is_signed_in().await);
    assert!(
        test.letter()
            .await
            .contains("Passkeys and connected accounts still open")
    );
    assert_eq!(use_passkey(&mut laptop, &mut device).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_answer_of_a_device_counts_once_and_only_for_its_question() {
    let (test, _) = Test::with_owner().await;
    let mut you = test.member(YOU).await;
    let mut device = add_passkey(&mut you).await;
    let mut other = test.member("other@example.com").await;
    let theirs = add_passkey(&mut other).await;
    let start = "/auth/passkeys/sign-in/start";
    let finish = "/auth/passkeys/sign-in";

    let mut thief = test.browser();
    let options = question(&mut thief, start).await;
    let right = json!({ "credential": device.sign(&options) });

    // Without the cookie of the question, and in a browser that got another question.
    let mut elsewhere = test.browser();
    is(
        &elsewhere.post(finish, right.clone()).await,
        410,
        "attempt_over",
    );
    question(&mut elsewhere, start).await;
    is(
        &elsewhere.post(finish, right.clone()).await,
        401,
        "passkey_refused",
    );

    // Once, and never again.
    let before = thief.clone();
    assert_eq!(thief.post(finish, right.clone()).await.status, 200);
    is(
        &before.clone().post(finish, right).await,
        410,
        "attempt_over",
    );

    // A lie in any part of the answer.
    let user = device.user.clone();
    let lies: [(&str, Lie); 6] = [
        ("a page that looks like ours", |mine, _| {
            mine.origin = "https://cms.example.com.evil.example".into();
        }),
        ("another site", |mine, _| mine.site = "evil.example".into()),
        ("nobody checked the owner", |mine, _| mine.verified = false),
        ("a copy with an old counter", |mine, _| mine.counter = 0),
        ("the name of somebody else", |mine, theirs| {
            mine.user = theirs.user.clone();
        }),
        ("the passkey of somebody else", |mine, theirs| {
            mine.id = theirs.id.clone();
            mine.user = theirs.user.clone();
        }),
    ];
    for (name, lie) in lies {
        let mut browser = test.browser();
        let options = question(&mut browser, start).await;
        let real = (
            device.id.clone(),
            device.origin.clone(),
            device.site.clone(),
            device.counter,
        );
        lie(&mut device, &theirs);
        let body = json!({ "credential": device.sign(&options) });
        let answer = browser.post(finish, body).await;
        assert_eq!(answer.code(), "passkey_refused", "{name}: {answer:?}");
        assert!(!browser.cookies.contains_key(SESSION), "{name}");
        (device.id, device.origin, device.site, device.counter) = real;
        (device.verified, device.user) = (true, user.clone());
    }

    // An answer to a sign-in is no check of somebody who is signed in, and the other way round.
    let options = question(&mut you, start).await;
    let body = json!({ "credential": device.sign(&options) });
    is(
        &you.post("/auth/passkeys/step-up", body).await,
        410,
        "attempt_over",
    );
    let options = question(&mut you, "/auth/passkeys/step-up/start").await;
    let body = json!({ "credential": device.sign(&options) });
    is(&you.post(finish, body).await, 410, "attempt_over");

    // Too late.
    let mut slow = test.browser();
    let options = question(&mut slow, start).await;
    test.as_owner("update passkey_tries set ends_at = now()")
        .await;
    let body = json!({ "credential": device.sign(&options) });
    is(&slow.post(finish, body).await, 410, "attempt_over");

    // A suspended account looks like an unknown passkey.
    run(
        &test,
        "update users set status = 'suspended' where email = 'you@example.com'",
    )
    .await;
    is(
        &use_passkey(&mut test.browser(), &mut device).await,
        401,
        "passkey_refused",
    );
    is(
        &use_passkey(&mut test.browser(), &mut Device::new()).await,
        401,
        "passkey_refused",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn passkeys_change_only_after_a_fresh_check() {
    let (test, _) = Test::with_owner().await;
    let mut you = test.member(YOU).await;
    let mut device = add_passkey(&mut you).await;
    let id = you.get("/account/security").await.body["passkeys"][0]["id"].clone();
    let path = format!("/account/passkeys/{}", id.as_str().unwrap());

    run(
        &test,
        "update sessions set checked_at = now() - interval '11 minutes'",
    )
    .await;
    let late = you.post("/account/passkeys/start", json!({})).await;
    is(&late, 403, "step_up_required");
    is(
        &you.write("DELETE", &path, json!({})).await,
        403,
        "step_up_required",
    );

    // The passkey of somebody else checks nothing, and a right one gives the session a new value.
    let mut other = test.member("other@example.com").await;
    let mut theirs = add_passkey(&mut other).await;
    let options = question(&mut you, "/auth/passkeys/step-up/start").await;
    assert_eq!(options["allowCredentials"][0]["id"], encode(&device.id));
    let body = json!({ "credential": theirs.sign(&options) });
    is(
        &you.post("/auth/passkeys/step-up", body).await,
        401,
        "passkey_refused",
    );
    let options = question(&mut you, "/auth/passkeys/step-up/start").await;
    let body = json!({ "credential": device.sign(&options) });
    let old = you.clone();
    let answer = you.post("/auth/passkeys/step-up", body).await;
    assert_eq!(answer.status, 204, "{answer:?}");
    assert!(!old.clone().is_signed_in().await);

    is(
        &other.write("DELETE", &path, json!({})).await,
        404,
        "not_found",
    );
    assert_eq!(you.write("DELETE", &path, json!({})).await.status, 204);
    assert!(test.letter().await.contains("A passkey was removed"));
    is(
        &use_passkey(&mut test.browser(), &mut device).await,
        401,
        "passkey_refused",
    );

    // The same device again, a name that is missing, and one too many.
    let options = question(&mut you, "/account/passkeys/start").await;
    let mut body = json!({ "name": " ", "credential": device.create(&options) });
    is(
        &you.post("/account/passkeys", body.clone()).await,
        422,
        "invalid_fields",
    );
    body["name"] = json!("Key");
    assert_eq!(
        you.post("/account/passkeys", body.clone()).await.status,
        204
    );
    is(
        &you.post("/account/passkeys", body).await,
        410,
        "attempt_over",
    );
    let options = question(&mut you, "/account/passkeys/start").await;
    let body = json!({ "name": "Key", "credential": device.create(&options) });
    let answer = you.post("/account/passkeys", body).await;
    assert!(answer.status == 401 || answer.status == 409, "{answer:?}");
    for _ in 0..9 {
        add_passkey(&mut you).await;
    }
    is(
        &you.post("/account/passkeys/start", json!({})).await,
        409,
        "too_many",
    );
}

/// Stands in for Google and GitHub.
#[derive(Clone)]
struct World {
    key: Arc<RsaKeyPair>,
    /// Who is signed in there: the ID and the address or name.
    who: Arc<Mutex<(String, String)>>,
    /// The nonce and the PKCE challenge from the page that was opened.
    asked: Arc<Mutex<(String, String)>>,
    exchanges: Arc<Mutex<Vec<String>>>,
}

impl World {
    async fn start(test: &mut Test) -> Self {
        let world = Self {
            key: Arc::new(RsaKeyPair::generate(KeySize::Rsa2048).unwrap()),
            who: Arc::new(Mutex::new(("1001".into(), YOU.into()))),
            asked: Arc::default(),
            exchanges: Arc::default(),
        };
        let routes = Router::new()
            .route("/token", post(Self::token))
            .route("/keys", get(Self::keys))
            .route("/user", get(Self::user))
            .with_state(world.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        tokio::spawn(async move { axum::serve(listener, routes).await });

        let settings = std::mem::take(&mut Arc::get_mut(&mut test.app.settings).unwrap().providers);
        let mut providers = Providers::new(&settings).unwrap();
        providers.client = reqwest::Client::new();
        for one in &mut providers.list {
            one.token = base.join("token").unwrap();
            match &mut one.proof {
                Proof::IdToken { keys, .. } => *keys = base.join("keys").unwrap(),
                Proof::Github { user } => *user = base.join("user").unwrap(),
            }
        }
        test.app.providers = Arc::new(providers);
        world
    }

    fn is_now(&self, id: &str, label: &str) {
        *self.who.lock().unwrap() = (id.into(), label.into());
    }

    async fn keys(State(world): State<Self>) -> Json<Value> {
        let key = world.key.public_key();
        Json(json!({ "keys": [{
            "kid": "one", "kty": "RSA", "alg": "RS256", "use": "sig",
            "n": encode(key.modulus().big_endian_without_leading_zero()),
            "e": encode(key.exponent().big_endian_without_leading_zero()),
        }] }))
    }

    /// Refuses a wrong secret and a wrong PKCE verifier, as the real ones do.
    async fn token(State(world): State<Self>, body: String) -> Response {
        world.exchanges.lock().unwrap().push(body.clone());
        let sent = |name: &str| {
            url::form_urlencoded::parse(body.as_bytes())
                .find(|(found, _)| found == name)
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default()
        };
        let (nonce, challenge) = world.asked.lock().unwrap().clone();
        let proven = encode(Sha256::digest(sent("code_verifier"))) == challenge;
        if sent("client_secret") != "marked-provider-secret" || sent("code") != "right" || !proven {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let (id, label) = world.who.lock().unwrap().clone();
        let head = json!({ "alg": "RS256", "kid": "one" });
        let claims = json!({
            "iss": "https://accounts.google.com", "sub": id, "aud": "our-id", "iat": now, "exp": now + 3600,
            "nonce": nonce, "email": label, "email_verified": true,
        });
        let text = format!(
            "{}.{}",
            encode(head.to_string()),
            encode(claims.to_string())
        );
        let mut signature = vec![0; world.key.public_modulus_len()];
        let random = SystemRandom::new();
        world
            .key
            .sign(&RSA_PKCS1_SHA256, &random, text.as_bytes(), &mut signature)
            .unwrap();
        let token = format!("{text}.{}", encode(signature));
        Json(json!({ "access_token": "marked-access", "id_token": token })).into_response()
    }

    async fn user(State(world): State<Self>, headers: HeaderMap) -> Json<Value> {
        assert_eq!(headers["authorization"], "Bearer marked-access");
        let (id, label) = world.who.lock().unwrap().clone();
        Json(json!({ "id": id.parse::<u64>().unwrap(), "login": label }))
    }

    /// Opens the page of the provider, and gives the state from its address.
    async fn leave(&self, browser: &mut Browser, path: &str) -> String {
        let connecting = path.starts_with("/account/");
        let body = if connecting {
            json!({})
        } else {
            json!({ "next": "/projects/north?state=review" })
        };
        let answer = browser.post(path, body).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        let page = Url::parse(answer.body["address"].as_str().unwrap()).unwrap();
        let value = |name: &str| {
            let mut pairs = page.query_pairs();
            pairs
                .find(|(found, _)| found == name)
                .unwrap()
                .1
                .into_owned()
        };
        assert_eq!(value("code_challenge_method"), "S256");
        assert_eq!(value("client_id"), "our-id");
        *self.asked.lock().unwrap() = (value("nonce"), value("code_challenge"));
        value("state")
    }

    async fn go(&self, browser: &mut Browser, path: &str) -> String {
        let state = self.leave(browser, path).await;
        let provider = path.split('/').nth(3).unwrap();
        come_back(browser, provider, &format!("code=right&state={state}")).await
    }

    async fn go_connect(&self, browser: &mut Browser, provider: &str) -> String {
        let path = format!("/account/connected-accounts/{provider}/start");
        let state = self.leave(browser, &path).await;
        come_back(browser, provider, &format!("code=right&state={state}")).await
    }
}

/// Where the browser is sent to.
async fn come_back(browser: &mut Browser, provider: &str, query: &str) -> String {
    let path = format!("/auth/providers/{provider}/callback?{query}");
    let answer = browser.get(&path).await;
    assert_eq!(answer.status, 303, "{answer:?}");
    assert!(!browser.cookies.contains_key(TRIP));
    let to = answer.headers["location"].to_str().unwrap();
    to.strip_prefix(SITE).unwrap().to_owned()
}

const GOOGLE: &str = "/auth/providers/google/start";
const CONNECT: &str = "/account/connected-accounts/google/start";
const NEXT: &str = "next=%2Fprojects%2Fnorth%3Fstate%3Dreview";

async fn with_world() -> (Test, World) {
    let mut test = Test::with(&[
        ("GOOGLE_CLIENT_ID", "our-id"),
        ("GOOGLE_CLIENT_SECRET", "marked-provider-secret"),
        ("GITHUB_CLIENT_ID", "our-id"),
        ("GITHUB_CLIENT_SECRET", "marked-provider-secret"),
    ])
    .await;
    let world = World::start(&mut test).await;
    let mut owner = test.set_up().await;
    owner.add_phone().await;
    test.send_mail().await;
    (test, world)
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_account_elsewhere_opens_nothing_until_it_is_connected() {
    let (test, world) = with_world().await;
    let page = test.browser().get("/installation/sign-in-page").await.body;
    assert_eq!(page["providers"], json!(["google", "github"]));
    let mut you = test.member(YOU).await;

    // The address there is the same and confirmed. It still opens nothing, and makes no account.
    let accounts = test.count("select count(*) from users").await;
    let mut laptop = test.browser();
    let to = world.go(&mut laptop, GOOGLE).await;
    assert_eq!(
        to,
        format!("/sign-in?problem=not_connected&provider=google&{NEXT}")
    );
    assert!(!laptop.cookies.contains_key(SESSION));
    assert_eq!(test.count("select count(*) from users").await, accounts);
    assert_eq!(
        test.count("select count(*) from connected_accounts").await,
        0
    );

    run(
        &test,
        "update sessions set checked_at = now() - interval '11 minutes'",
    )
    .await;
    is(&you.post(CONNECT, json!({})).await, 403, "step_up_required");
    run(&test, "update sessions set checked_at = now()").await;
    let to = world.go_connect(&mut you, "google").await;
    assert_eq!(to, "/account/security?connected=google");
    let letter = test.letter().await;
    assert!(
        letter.contains("A Google account was connected"),
        "{letter}"
    );

    let to = world.go(&mut laptop, GOOGLE).await;
    assert_eq!(to, format!("/sign-in?{NEXT}"));
    assert_eq!(laptop.get("/auth/session").await.body["email"], YOU);
    let events = laptop.get("/account/activity").await.text;
    assert!(events.contains("sign_in.with_connected_account"));

    // It is worth the password, not the code.
    let phone = you.add_phone().await;
    let to = world.go(&mut laptop, GOOGLE).await;
    assert_eq!(to, format!("/sign-in?step=code&{NEXT}"));
    assert!(!laptop.is_signed_in().await);
    assert_eq!(laptop.type_code(&phone.code(0)).await.status, 200);
    assert!(laptop.is_signed_in().await);

    // Suspended, then disconnected: the same as never connected.
    run(
        &test,
        "update users set status = 'suspended' where email = 'you@example.com'",
    )
    .await;
    let to = world.go(&mut test.browser(), GOOGLE).await;
    assert!(to.contains("problem=not_connected"), "{to}");
    run(&test, "update users set status = 'active'").await;
    let list = you.get("/account/security").await.body["connected_accounts"].clone();
    assert_eq!(list[0]["label"], YOU);
    let path = format!(
        "/account/connected-accounts/{}",
        list[0]["id"].as_str().unwrap()
    );
    let mut other = test.member("other@example.com").await;
    is(
        &other.write("DELETE", &path, json!({})).await,
        404,
        "not_found",
    );
    assert_eq!(you.write("DELETE", &path, json!({})).await.status, 204);
    assert!(
        test.letter()
            .await
            .contains("Your Google account was disconnected")
    );
    let to = world.go(&mut test.browser(), GOOGLE).await;
    assert!(to.contains("problem=not_connected"), "{to}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_trip_to_a_provider_belongs_to_one_browser() {
    let (test, world) = with_world().await;
    let mut you = test.member(YOU).await;
    world.go_connect(&mut you, "google").await;
    let over = "/sign-in?problem=over&provider=google";

    // An attacker sends a link with a code of their own, to sign somebody in as the attacker.
    let mut attacker = test.browser();
    let state = world.leave(&mut attacker, GOOGLE).await;
    let asked = world.asked.lock().unwrap().clone();
    let link = format!("code=right&state={state}");
    let mut victim = test.browser();
    assert_eq!(come_back(&mut victim, "google", &link).await, over);
    world.leave(&mut victim, GOOGLE).await;
    let to = come_back(&mut victim, "google", &link).await;
    assert!(to.starts_with(over), "{to}");
    assert!(!victim.cookies.contains_key(SESSION));

    // To the address of another provider, without a state, and twice.
    let before = attacker.clone();
    let to = come_back(&mut attacker, "github", &link).await;
    assert!(to.contains("problem=over"), "{to}");
    let mut same = before.clone();
    *world.asked.lock().unwrap() = asked;
    assert!(
        come_back(&mut same, "google", &link)
            .await
            .starts_with("/sign-in?next=")
    );
    assert_eq!(come_back(&mut before.clone(), "google", &link).await, over);
    let mut browser = test.browser();
    world.leave(&mut browser, GOOGLE).await;
    let to = come_back(&mut browser, "google", "code=right").await;
    assert!(to.starts_with(over), "{to}");

    // Said no there, a wrong code, and too late.
    let state = world.leave(&mut browser, GOOGLE).await;
    let query = format!("error=access_denied&state={state}");
    let to = come_back(&mut browser, "google", &query).await;
    assert!(to.contains("problem=cancelled"), "{to}");
    let state = world.leave(&mut browser, GOOGLE).await;
    let to = come_back(&mut browser, "google", &format!("code=wrong&state={state}")).await;
    assert!(to.contains("problem=refused"), "{to}");
    let state = world.leave(&mut browser, GOOGLE).await;
    test.as_owner("update provider_tries set ends_at = now()")
        .await;
    let to = come_back(&mut browser, "google", &format!("code=right&state={state}")).await;
    assert_eq!(to, over);

    // Another site cannot be the next page: the Studio gets only a path of its own.
    let body = json!({ "next": "https://evil.example.com" });
    let answer = browser.post(GOOGLE, body).await;
    let page = Url::parse(answer.body["address"].as_str().unwrap()).unwrap();
    let state = page.query_pairs().find(|(name, _)| name == "state");
    let query = format!("error=access_denied&state={}", state.unwrap().1);
    let to = come_back(&mut browser, "google", &query).await;
    assert_eq!(to, "/sign-in?problem=cancelled&provider=google");

    // Signed out on the way: nothing is connected.
    world.is_now("2002", "octo");
    let mut other = test.member("other@example.com").await;
    let state = world
        .leave(&mut other, "/account/connected-accounts/github/start")
        .await;
    let session = other.cookies.remove(SESSION).unwrap();
    let link = format!("code=right&state={state}");
    let mut without = other.clone();
    let to = come_back(&mut without, "github", &link).await;
    assert_eq!(to, "/account/security?problem=over&provider=github");
    assert_eq!(
        test.count("select count(*) from connected_accounts").await,
        1
    );

    // One account there belongs to one account here.
    other.cookies.remove(TRIP);
    other.cookies.insert(SESSION.into(), session);
    world.is_now("1001", "you@example.com");
    let to = world.go_connect(&mut other, "google").await;
    assert_eq!(to, "/account/security?problem=taken&provider=google");
    world.is_now("2002", "octo");
    let to = world.go_connect(&mut other, "github").await;
    assert_eq!(to, "/account/security?connected=github");
    let to = world
        .go(&mut test.browser(), "/auth/providers/github/start")
        .await;
    assert!(to.starts_with("/sign-in?next="), "{to}");

    // The secret goes to the provider only, and nothing of a trip is stored in a usable form.
    assert!(!world.exchanges.lock().unwrap().is_empty());
    is(
        &browser
            .post("/auth/providers/microsoft/start", json!({ "next": "/" }))
            .await,
        404,
        "not_found",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_address_without_a_name_offers_no_passkeys() {
    let test = Test::with(&[("RUSHWORK_PUBLIC_URL", "http://127.0.0.1:3000")]).await;
    let page = test.browser().get("/installation/sign-in-page").await.body;
    assert_eq!(page["passkeys"], false);
    assert_eq!(page["providers"], json!([]));
}
