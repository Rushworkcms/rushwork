//! A fresh database, a stand-in mail server and a stand-in leak service for each test.
//! Needs PostgreSQL with the roles from docker/postgres/roles.sh. `DATABASE_ADMIN_URL` may create databases.
#![allow(dead_code)]

use std::{
    collections::{BTreeMap, HashMap},
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{ConnectInfo, DefaultBodyLimit, Path, State},
    http::{HeaderMap, Method, Request, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use rushwork::{
    App,
    config::{MailSettings, Settings},
    database,
    outgoing::{Dns, Reply},
    routes,
    workers::Worker,
};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sqlx::{Connection, Executor, PgConnection, PgPool};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use tower::ServiceExt;
use url::Url;

pub const SITE: &str = "https://cms.example.com";
pub const PASSWORD: &str = "velvet anchor tumbles north";
pub const OTHER_PASSWORD: &str = "seven quiet lanterns drift";
/// The stand-in leak service knows this one.
pub const LEAKED: &str = "plum orchard whistles twice";

pub fn env(name: &str) -> String {
    dotenvy::dotenv().ok();
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

fn in_database(url: &str, name: &str) -> String {
    let mut url = Url::parse(url).unwrap();
    url.set_path(name);
    url.into()
}

/// Stands in for the DNS of the whole world. Both of its resolvers say the same, unless a test says otherwise.
#[derive(Default)]
pub struct Names(Mutex<HashMap<String, Vec<Option<Reply>>>>);

impl Names {
    pub fn set(&self, name: &str, replies: Vec<Option<Reply>>) {
        self.0.lock().unwrap().insert(name.to_owned(), replies);
    }

    pub fn texts(&self, name: &str, texts: &[&str]) {
        let reply = Some(Reply {
            texts: texts.iter().map(|text| (*text).to_owned()).collect(),
            signed: false,
        });
        self.set(name, vec![reply.clone(), reply]);
    }
}

/// Stands in for the object storage. It does not check signatures: `storage.rs` compares those with the
/// published examples. It keeps what was sent under `/bucket/key`, with the headers.
#[derive(Clone, Default)]
pub struct Shelf(Arc<Mutex<Inside>>);

pub type Stored = (Vec<u8>, HeaderMap);

#[derive(Default)]
struct Inside {
    files: HashMap<String, Stored>,
    /// Uploads that are not finished, by their place and with their parts.
    parts: HashMap<String, BTreeMap<u64, Vec<u8>>>,
    /// Copies wait until a test lets them go on.
    slow: bool,
}

impl Shelf {
    pub async fn start() -> (Self, String) {
        let shelf = Self::default();
        let routes = Router::new()
            .fallback(Self::answer)
            .layer(DefaultBodyLimit::disable())
            .with_state(shelf.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, routes).await });
        (shelf, url)
    }

    async fn answer(
        State(shelf): State<Self>,
        method: Method,
        uri: Uri,
        headers: HeaderMap,
        body: Bytes,
    ) -> Response {
        while headers.contains_key("x-amz-copy-source") && shelf.0.lock().unwrap().slow {
            wait(20).await;
        }
        let mut inside = shelf.0.lock().unwrap();
        let path = uri.path().to_owned();
        let query = uri.query().unwrap_or_default();
        let signed = headers.contains_key("authorization") || query.contains("X-Amz-Signature=");
        if !signed {
            return StatusCode::FORBIDDEN.into_response();
        }
        let asked = |name: &str| {
            let mut pairs = url::form_urlencoded::parse(query.as_bytes());
            pairs
                .find(|(key, _)| key == name)
                .map(|pair| pair.1.into_owned())
        };
        if asked("uploads").is_some() {
            inside.parts.insert(path, BTreeMap::new());
            return "<UploadId>one+two</UploadId>".into_response();
        }
        if asked("uploadId").is_some() {
            return Self::in_parts(&mut inside, &method, path, asked("partNumber"), &body);
        }
        let files = &mut inside.files;
        match method {
            Method::PUT => {
                let source = headers.get("x-amz-copy-source");
                let bytes = match source.map(|source| source.to_str().unwrap()) {
                    Some(source) => match files.get(source) {
                        Some((bytes, _)) => bytes.clone(),
                        None => return StatusCode::NOT_FOUND.into_response(),
                    },
                    None => body.to_vec(),
                };
                files.insert(path, (bytes, headers));
                StatusCode::OK.into_response()
            }
            Method::DELETE => {
                files.remove(&path);
                StatusCode::NO_CONTENT.into_response()
            }
            _ => {
                let Some((bytes, _)) = files.get(&path) else {
                    return StatusCode::NOT_FOUND.into_response();
                };
                let Some(range) = headers.get("range") else {
                    return bytes.clone().into_response();
                };
                let range = range.to_str().unwrap().strip_prefix("bytes=").unwrap();
                let (first, last) = range.split_once('-').unwrap();
                let first: usize = first.parse().unwrap();
                let last = last.parse::<usize>().unwrap().min(bytes.len() - 1);
                let part = bytes[first..=last].to_vec();
                let range = format!("bytes {first}-{last}/{}", bytes.len());
                (
                    StatusCode::PARTIAL_CONTENT,
                    [("content-range", range)],
                    part,
                )
                    .into_response()
            }
        }
    }

    fn in_parts(
        inside: &mut Inside,
        method: &Method,
        path: String,
        number: Option<String>,
        body: &[u8],
    ) -> Response {
        let Some(parts) = inside.parts.get_mut(&path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        match *method {
            Method::PUT => {
                parts.insert(number.unwrap().parse().unwrap(), body.to_vec());
            }
            Method::GET => {
                let parts = parts.iter().map(|(number, bytes)| {
                    format!("<Part><PartNumber>{number}</PartNumber><ETag>&quot;{number}&quot;</ETag><Size>{}</Size></Part>", bytes.len())
                });
                return parts.collect::<String>().into_response();
            }
            Method::POST => {
                assert!(body.starts_with(b"<CompleteMultipartUpload><Part>"));
                let whole = inside.parts.remove(&path).unwrap();
                let whole = whole.into_values().flatten().collect();
                inside.files.insert(path, (whole, HeaderMap::new()));
            }
            _ => {
                inside.parts.remove(&path);
            }
        }
        StatusCode::OK.into_response()
    }

    pub fn put(&self, path: &str, bytes: &[u8]) {
        let file = (bytes.to_vec(), HeaderMap::new());
        self.0.lock().unwrap().files.insert(path.to_owned(), file);
    }

    pub fn get(&self, path: &str) -> Option<Stored> {
        self.0.lock().unwrap().files.get(path).cloned()
    }

    pub fn paths(&self, bucket: &str) -> Vec<String> {
        let start = format!("/{bucket}/");
        let inside = self.0.lock().unwrap();
        let mut paths: Vec<_> = inside
            .files
            .keys()
            .filter(|path| path.starts_with(&start))
            .cloned()
            .collect();
        paths.sort();
        paths
    }

    /// What the browser does with the address for one part.
    pub async fn put_part(&self, url: &Url, part: &[u8]) {
        let request = reqwest::Client::new().put(url.as_str());
        let answer = request.body(part.to_vec()).send().await.unwrap();
        assert_eq!(answer.status(), 200);
    }

    pub fn unfinished(&self) -> usize {
        self.0.lock().unwrap().parts.len()
    }

    pub fn slow_copies(&self, slow: bool) {
        self.0.lock().unwrap().slow = slow;
    }
}

/// Stands in for clamd. What it says comes from the test, and `None` closes the door without a word.
#[derive(Clone, Default)]
pub struct Scanner {
    pub says: Arc<Mutex<Option<&'static str>>>,
    /// Everything it was given, one after the other.
    pub given: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Scanner {
    pub async fn start() -> (Self, String) {
        let scanner = Self::default();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let own = scanner.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let _ = own.answer(stream).await;
            }
        });
        (scanner, address)
    }

    pub fn say(&self, words: Option<&'static str>) {
        *self.says.lock().unwrap() = words;
    }

    async fn answer(&self, mut stream: tokio::net::TcpStream) -> std::io::Result<()> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let Some(words) = *self.says.lock().unwrap() else {
            return Ok(());
        };
        let mut start = [0; 10];
        stream.read_exact(&mut start).await?;
        assert_eq!(&start, b"zINSTREAM\0");
        let mut whole = Vec::new();
        loop {
            let length = stream.read_u32().await?;
            if length == 0 {
                break;
            }
            let mut piece = vec![0; length as usize];
            stream.read_exact(&mut piece).await?;
            whole.extend(piece);
        }
        self.given.lock().unwrap().push(whole);
        stream.write_all(words.as_bytes()).await
    }
}

type Later<'a, T> = std::pin::Pin<Box<dyn Future<Output = T> + Send + 'a>>;

impl Dns for Names {
    fn texts<'a>(&'a self, name: &'a str) -> Later<'a, Vec<Option<Reply>>> {
        let nothing = Some(Reply {
            texts: Vec::new(),
            signed: false,
        });
        let known = self.0.lock().unwrap().get(name).cloned();
        Box::pin(async move { known.unwrap_or_else(|| vec![nothing.clone(), nothing]) })
    }

    fn addresses<'a>(&'a self, _: &'a str) -> Later<'a, Option<Vec<std::net::IpAddr>>> {
        Box::pin(async { Some(vec![std::net::Ipv4Addr::LOCALHOST.into()]) })
    }
}

pub struct Test {
    pub app: App,
    pub worker: Worker,
    pub dns: Arc<Names>,
    pub mail: Arc<Mutex<Vec<String>>>,
    /// The app role, for looking at what was stored.
    pub database: PgPool,
    pub owner_url: String,
    name: String,
    values: HashMap<String, String>,
}

pub fn key(seed: u8) -> String {
    use base64::Engine;
    let bytes: [u8; 32] = std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(seed));
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

impl Drop for Test {
    fn drop(&mut self) {
        let name = self.name.clone();
        let _ = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let mut admin = PgConnection::connect(&env("DATABASE_ADMIN_URL"))
                    .await
                    .unwrap();
                let drop = format!("drop database if exists {name} with (force)");
                let _ = admin
                    .execute(sqlx::raw_sql(sqlx::AssertSqlSafe(drop)))
                    .await;
            });
        })
        .join();
    }
}

impl Test {
    pub async fn new() -> Self {
        Self::with(&[]).await
    }

    pub async fn with(change: &[(&str, &str)]) -> Self {
        let name = Self::empty_database().await;
        let owner_url = in_database(&env("DATABASE_MIGRATION_URL"), &name);
        database::migrate(&owner_url.clone().into()).await.unwrap();
        Self::on(name, owner_url, change).await
    }

    /// A database that is only as far as this migration, and the way to the newest state. For testing an update with data.
    pub async fn before(version: i64) -> (String, String) {
        let name = Self::empty_database().await;
        let owner_url = in_database(&env("DATABASE_MIGRATION_URL"), &name);
        let mut owner = PgConnection::connect(&owner_url).await.unwrap();
        database::MIGRATIONS
            .run_to(version - 1, &mut owner)
            .await
            .unwrap();
        (name, owner_url)
    }

    /// Copies every row into a database that is less far, column by column. What the older one does not know stays behind.
    pub async fn copy_to(&self, older: &str) {
        let connect = async |name: &str| {
            let url = in_database(&env("DATABASE_ADMIN_URL"), name);
            PgConnection::connect(&url).await.unwrap()
        };
        let (mut from, mut to) = (connect(&self.name).await, connect(older).await);
        to.execute("set session_replication_role = replica")
            .await
            .unwrap();
        let tables: Vec<(String, String)> = sqlx::query_as(
            "select table_name::text, string_agg(quote_ident(column_name), ', ')
             from information_schema.columns join pg_tables on tablename = table_name and schemaname = table_schema
             where table_schema = 'public' and table_name <> '_sqlx_migrations' and is_generated = 'NEVER' group by 1",
        )
        .fetch_all(&mut to)
        .await
        .unwrap();
        for (table, columns) in tables {
            let read =
                format!("select coalesce(jsonb_agg(to_jsonb(t)), '[]')::text from {table} t");
            let rows: String = sqlx::query_scalar(sqlx::AssertSqlSafe(read))
                .fetch_one(&mut from)
                .await
                .unwrap();
            // Some rows are there from the start, such as those of the whole installation.
            let clear = format!("delete from {table}");
            to.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(clear)))
                .await
                .unwrap();
            let write = format!(
                "insert into {table} ({columns}) overriding system value
                 select {columns} from jsonb_populate_recordset(null::{table}, $1::jsonb)"
            );
            sqlx::query(sqlx::AssertSqlSafe(write))
                .bind(rows)
                .execute(&mut to)
                .await
                .unwrap();
        }
    }

    async fn empty_database() -> String {
        let name = format!("rushwork_test_{}", uuid::Uuid::now_v7().simple());
        let mut admin = PgConnection::connect(&env("DATABASE_ADMIN_URL"))
            .await
            .unwrap();
        for statement in [
            format!("create database {name} owner rushwork_owner"),
            format!("grant connect on database {name} to rushwork_app, rushwork_delivery"),
        ] {
            admin
                .execute(sqlx::raw_sql(sqlx::AssertSqlSafe(statement)))
                .await
                .unwrap();
        }
        let mut inside = PgConnection::connect(&in_database(&env("DATABASE_ADMIN_URL"), &name))
            .await
            .unwrap();
        inside
            .execute("alter schema public owner to rushwork_owner; grant usage on schema public to rushwork_app, rushwork_delivery")
            .await
            .unwrap();
        name
    }

    pub async fn on(name: String, owner_url: String, change: &[(&str, &str)]) -> Self {
        let url = in_database(&env("DATABASE_URL"), &name);
        let mail = Arc::new(Mutex::new(Vec::new()));
        let mail_port = mail_server(mail.clone()).await;
        let leak_url = leak_service().await;

        let mut values: HashMap<String, String> = [
            ("RUSHWORK_PUBLIC_URL", SITE.to_owned()),
            ("DATABASE_URL", url.clone()),
            (
                "DATABASE_DELIVERY_URL",
                in_database(&env("DATABASE_DELIVERY_URL"), &name),
            ),
            ("RUSHWORK_PASSWORD_KEY", key(1)),
            ("RUSHWORK_TWO_STEP_KEY", key(2)),
            ("RUSHWORK_SIGNING_KEY", key(3)),
            ("REGISTRATION_MODE", "open".to_owned()),
            ("LEAK_CHECK_URL", leak_url),
            ("SMTP_URL", format!("smtp://127.0.0.1:{mail_port}")),
            ("MAIL_FROM", "Rushwork <cms@example.com>".to_owned()),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
        for (name, value) in change {
            values.insert((*name).to_owned(), (*value).to_owned());
        }
        let read = |name: &str| values.get(name).cloned();
        let settings = Settings::read(&read).unwrap();
        let database = database::connect(&settings.database_url).await.unwrap();
        let redis = settings
            .redis_url
            .as_ref()
            .map(|url| database::connect_redis(url).unwrap());
        let delivery = database::connect_delivery(&settings.delivery_url)
            .await
            .unwrap();
        let dns = Arc::new(Names::default());
        let worker = Worker::new(
            database.clone(),
            Settings::read(&read).unwrap(),
            MailSettings::read(&read).unwrap(),
            dns.clone(),
        )
        .unwrap();
        Self {
            app: App::new(settings, database.clone(), delivery, redis).unwrap(),
            worker,
            dns,
            mail,
            database,
            owner_url,
            name,
            values,
        }
    }

    /// The same installation after a restart with other settings.
    pub async fn restarted(&self, change: &[(&str, String)]) -> App {
        let mut values = self.values.clone();
        for (name, value) in change {
            values.insert((*name).to_owned(), value.clone());
        }
        let settings = Settings::read(&|name| values.get(name).cloned()).unwrap();
        App::new(
            settings,
            self.database.clone(),
            self.app.delivery.clone(),
            None,
        )
        .unwrap()
    }

    /// Runs SQL as the owner of the tables, without row security, to look at everything or to move time.
    pub async fn as_owner(&self, sql: &'static str) -> Vec<sqlx::postgres::PgRow> {
        let mut admin = self.admin().await;
        sqlx::query(sql).fetch_all(&mut admin).await.unwrap()
    }

    pub async fn admin(&self) -> PgConnection {
        PgConnection::connect(&in_database(&env("DATABASE_ADMIN_URL"), &self.name))
            .await
            .unwrap()
    }

    /// One number, seen without row security.
    pub async fn really(&self, sql: &'static str) -> i64 {
        use sqlx::Row;
        self.as_owner(sql).await[0].get(0)
    }

    /// Waits until a query waits for a row that another transaction holds. False when that does not happen.
    pub async fn until_blocked(&self) -> bool {
        let waiting = "select count(*) from pg_stat_activity where datname = current_database() and wait_event_type = 'Lock'";
        for _ in 0..50 {
            if self.really(waiting).await > 0 {
                return true;
            }
            wait(30).await;
        }
        false
    }

    /// Finishes first setup, so that registration can be open.
    pub async fn with_owner() -> (Self, Browser) {
        let test = Self::new().await;
        let mut owner = test.set_up().await;
        owner.add_phone().await;
        test.send_mail().await;
        (test, owner)
    }

    pub async fn setup_code(&self) -> String {
        use rushwork::modules::{auth::domain::typed_code, installation};
        let code = typed_code::setup().unwrap();
        assert!(
            installation::save_setup_code(&self.database, typed_code::hash(&code))
                .await
                .unwrap()
        );
        code
    }

    pub async fn set_up(&self) -> Browser {
        let mut browser = self.browser();
        let code = self.setup_code().await;
        let body = json!({ "setup_code": code, "name": "Site Owner", "email": "owner@example.com", "password": PASSWORD });
        let answer = browser.post("/setup", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        self.send_mail().await;
        browser
    }

    /// Registers, confirms and signs in.
    pub async fn member(&self, email: &str) -> Browser {
        let mut browser = self.browser();
        let body = json!({ "name": "Your Name", "email": email, "password": PASSWORD });
        assert_eq!(browser.post("/auth/register", body).await.status, 202);
        let token = self.token().await;
        let answer = browser
            .post(
                "/auth/email/verify",
                json!({ "token": token, "password": PASSWORD }),
            )
            .await;
        assert_eq!(answer.status, 204, "{answer:?}");
        assert_eq!(browser.sign_in(email, PASSWORD).await.status, 200);
        self.send_mail().await;
        browser
    }

    /// Each browser has its own network address, so tests do not meet each other's limits by accident.
    pub fn browser(&self) -> Browser {
        Self::browser_for(self.app.clone())
    }

    pub fn browser_for(app: App) -> Browser {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Browser {
            router: routes::router(app),
            token: None,
            cookies: HashMap::new(),
            address: std::net::Ipv4Addr::from(0xC612_0000 + number).to_string(),
        }
    }

    pub async fn send_mail(&self) {
        while self.worker.work_once().await.unwrap() {}
    }

    pub fn letters(&self) -> Vec<String> {
        self.mail.lock().unwrap().clone()
    }

    /// Sends what waits, and returns the newest letter.
    pub async fn letter(&self) -> String {
        self.send_mail().await;
        self.letters().last().cloned().expect("a letter")
    }

    /// The token from the newest letter.
    pub async fn token(&self) -> String {
        token_in(&self.letter().await)
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.database)
            .await
            .unwrap()
    }
}

/// The same text with another last letter, so it is always a wrong one.
pub fn mistyped(text: &str) -> String {
    let last = if text.ends_with('A') { 'B' } else { 'A' };
    format!("{}{last}", &text[..text.len() - 1])
}

pub fn token_in(letter: &str) -> String {
    let (_, rest) = letter.split_once('#').expect("a link with a token");
    rest.chars()
        .take_while(|letter| letter.is_ascii_alphanumeric() || "-_".contains(*letter))
        .collect()
}

#[derive(Debug)]
pub struct Answer {
    pub status: StatusCode,
    pub body: Value,
    pub text: String,
    pub headers: axum::http::HeaderMap,
}

impl Answer {
    pub fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or_default()
    }
}

/// Stands in for an authenticator app.
#[derive(Clone)]
pub struct Phone {
    key: String,
    pub recovery_codes: Vec<String>,
}

impl Phone {
    pub fn new(key: &str) -> Self {
        Self {
            key: key.replace(' ', ""),
            recovery_codes: Vec::new(),
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    /// The code of this moment, or of `steps` times 30 seconds later. The server takes -1, 0 and 1,
    /// each once and only in rising order.
    pub fn code(&self, steps: i64) -> String {
        let secret = totp_rs::Secret::try_from_base32(&self.key).unwrap();
        let totp = totp_rs::Builder::new().with_secret(secret).build().unwrap();
        let now = time::OffsetDateTime::now_utc().unix_timestamp() + steps * 30;
        totp.generate(now as u64).to_string()
    }

    /// A code that none of the accepted steps gives.
    pub fn wrong(&self) -> String {
        let right: Vec<_> = (-3..=3).map(|steps| self.code(steps)).collect();
        (0..)
            .map(|number| format!("{number:06}"))
            .find(|code| !right.contains(code))
            .unwrap()
    }
}

#[derive(Clone)]
pub struct Browser {
    /// The cookies a token belongs to, and the token. Asking again each time would hit the limit.
    token: Option<(String, String)>,
    pub router: Router,
    pub cookies: HashMap<String, String>,
    pub address: String,
}

impl Browser {
    /// The bytes of a file. `send` reads text.
    pub async fn download(&mut self, path: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut request = self.request("GET", path).body(Body::empty()).unwrap();
        let peer: SocketAddr = format!("{}:40000", self.address).parse().unwrap();
        request.extensions_mut().insert(ConnectInfo(peer));
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = to_bytes(response.into_body(), 1 << 24).await.unwrap();
        (status, headers, bytes.to_vec())
    }

    pub async fn send(&mut self, mut request: Request<Body>) -> Answer {
        let peer: SocketAddr = format!("{}:40000", self.address).parse().unwrap();
        request.extensions_mut().insert(ConnectInfo(peer));
        let response = self.router.clone().oneshot(request).await.unwrap();
        for cookie in response.headers().get_all(header::SET_COOKIE) {
            let text = cookie.to_str().unwrap();
            assert!(
                text.ends_with("; Path=/; Secure; HttpOnly; SameSite=Lax"),
                "{text}"
            );
            let (name, value) = text.split(';').next().unwrap().split_once('=').unwrap();
            if value.is_empty() {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        Answer {
            status,
            headers,
            body: serde_json::from_str(&text).unwrap_or(Value::Null),
            text,
        }
    }

    pub fn request(&self, method: &str, path: &str) -> axum::http::request::Builder {
        let cookies: Vec<String> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "cms.example.com")
            .header(
                header::USER_AGENT,
                "Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0",
            )
            .header(header::COOKIE, cookies.join("; "))
    }

    pub async fn get(&mut self, path: &str) -> Answer {
        let request = self.request("GET", path).body(Body::empty()).unwrap();
        self.send(request).await
    }

    pub async fn csrf(&mut self) -> String {
        let cookies = |browser: &Self| format!("{:?}", browser.cookies);
        if let Some((owner, token)) = &self.token
            && *owner == cookies(self)
        {
            return token.clone();
        }
        let answer = self.get("/auth/csrf").await;
        let token = answer.body["token"].as_str().expect("a CSRF token");
        self.token = Some((cookies(self), token.to_owned()));
        token.to_owned()
    }

    pub async fn write(&mut self, method: &str, path: &str, body: Value) -> Answer {
        let token = self.csrf().await;
        let request = self
            .request(method, path)
            .header(header::ORIGIN, SITE)
            .header("sec-fetch-site", "same-origin")
            .header("x-csrf-token", token)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        self.send(request).await
    }

    pub async fn post(&mut self, path: &str, body: Value) -> Answer {
        self.write("POST", path, body).await
    }

    pub async fn sign_in(&mut self, email: &str, password: &str) -> Answer {
        self.post(
            "/auth/login",
            json!({ "email": email, "password": password }),
        )
        .await
    }

    /// Turns two-step codes on with the code before this one, so `code(0)` and `code(1)` are unused.
    pub async fn add_phone(&mut self) -> Phone {
        let answer = self.post("/auth/mfa/totp/setup", json!({})).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        let mut phone = Phone::new(answer.body["key"].as_str().unwrap());
        // The code before this one is only taken until this half minute ends.
        if time::OffsetDateTime::now_utc().unix_timestamp() % 30 == 29 {
            wait(1000).await;
        }
        let code = json!({ "code": phone.code(-1) });
        let answer = self.post("/auth/mfa/totp/confirm", code).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        phone.recovery_codes =
            serde_json::from_value(answer.body["recovery_codes"].clone()).unwrap();
        phone
    }

    /// The first half of a sign-in with two-step codes.
    pub async fn type_password(&mut self, email: &str) {
        let answer = self.sign_in(email, PASSWORD).await;
        assert_eq!(
            (answer.status.as_u16(), answer.text.as_str()),
            (200, r#"{"code_needed":true}"#)
        );
    }

    pub async fn type_code(&mut self, code: &str) -> Answer {
        self.post("/auth/mfa/totp/verify", json!({ "code": code }))
            .await
    }

    /// Creates a project and returns its page address.
    pub async fn project(&mut self, name: &str) -> String {
        let answer = self.post("/projects", json!({ "name": name })).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        answer.body["slug"].as_str().unwrap().to_owned()
    }

    pub async fn environment(&mut self, base: &str, kind: &str) -> String {
        let all = self.get(&format!("{base}/environments")).await;
        let all = all.body["environments"].as_array().unwrap();
        let found = all.iter().find(|one| one["kind"] == kind).unwrap();
        found["id"].as_str().unwrap().to_owned()
    }

    /// Brings every type that is different in development to this environment.
    pub async fn release_types(&mut self, test: &Test, base: &str, to: &str) {
        let to = self.environment(base, to).await;
        let path = format!("{base}/environments/{to}/promotions");
        let found = self.get(&format!("{path}?from=development")).await;
        let types: Vec<&Value> = found.body["types"]
            .as_array()
            .unwrap()
            .iter()
            .map(|of| &of["id"])
            .collect();
        let chosen = json!({ "from": "development", "types": types });
        let summary = self.post(&format!("{path}/check"), chosen.clone()).await;
        assert_eq!(summary.body["problems"], json!([]), "{summary:?}");
        let mut start = chosen;
        start["id"] = json!(uuid::Uuid::now_v7());
        start["seen"] = summary.body["seen"].clone();
        let started = self.post(&path, start).await;
        assert_eq!(started.status, 202, "{started:?}");
        test.send_mail().await;
        let id = started.body["id"].as_str().unwrap();
        let release = self.get(&format!("{base}/releases/{id}")).await;
        assert_eq!(release.body["state"], "finished", "{release:?}");
    }

    pub async fn role(&mut self, project: &str, name: &str) -> String {
        let answer = self.get(&format!("/projects/{project}/roles")).await;
        let roles = answer.body["roles"].as_array().unwrap();
        let role = roles.iter().find(|role| role["name"] == name).unwrap();
        role["id"].as_str().unwrap().to_owned()
    }

    pub async fn me(&mut self) -> String {
        let answer = self.get("/auth/session").await;
        answer.body["id"].as_str().unwrap().to_owned()
    }

    pub async fn is_signed_in(&mut self) -> bool {
        self.get("/auth/session").await.status == 200
    }
}

/// Knows just enough SMTP to take a message.
async fn mail_server(letters: Arc<Mutex<Vec<String>>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let letters = letters.clone();
            tokio::spawn(async move {
                let (reader, mut writer) = stream.into_split();
                let mut lines = BufReader::new(reader).lines();
                writer.write_all(b"220 test\r\n").await.ok()?;
                let mut letter: Option<String> = None;
                while let Some(line) = lines.next_line().await.ok()? {
                    let answer = match &mut letter {
                        Some(text) if line == "." => {
                            letters.lock().unwrap().push(decode(text));
                            letter = None;
                            "250 ok\r\n"
                        }
                        Some(text) => {
                            text.push_str(&line);
                            text.push('\n');
                            continue;
                        }
                        None if line.starts_with("DATA") => {
                            letter = Some(String::new());
                            "354 go\r\n"
                        }
                        None if line.contains("refused@") => "550 no such mailbox\r\n",
                        None if line.starts_with("QUIT") => "221 bye\r\n",
                        None => "250 ok\r\n",
                    };
                    writer.write_all(answer.as_bytes()).await.ok()?;
                }
                Some(())
            });
        }
    });
    port
}

/// Undoes quoted-printable, which mail uses for long lines and letters outside ASCII.
fn decode(text: &str) -> String {
    let text = text.replace("=\n", "");
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let hex = tail
            .get(..2)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (first, hex) {
            (b'=', Some(byte)) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            _ => {
                bytes.push(*first);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

async fn leak_service() -> String {
    let hash: String = Sha1::digest(LEAKED)
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    let routes = Router::new().route(
        "/range/{start}",
        get(async move |Path(start): Path<String>| {
            assert_eq!(start.len(), 5, "only 5 characters may leave the server");
            let known = if hash.starts_with(&start) {
                format!("{}:42\r\n", &hash[5..])
            } else {
                String::new()
            };
            format!("{known}{}:0\r\n", "0".repeat(35))
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(rushwork::server::run(
        listener,
        routes,
        rushwork::server::Limits::default(),
        std::future::pending(),
    ));
    format!("http://{address}/range")
}

pub async fn wait(milliseconds: u64) {
    tokio::time::sleep(Duration::from_millis(milliseconds)).await;
}

/// Every method and path of the API, with `{names}` in the path.
pub fn all_routes() -> Vec<(String, String)> {
    let description: Value = serde_json::from_str(&routes::openapi().unwrap()).unwrap();
    let mut all = Vec::new();
    for (path, methods) in description["paths"].as_object().unwrap() {
        for method in methods.as_object().unwrap().keys() {
            all.push((method.to_uppercase(), path.clone()));
        }
    }
    all
}
