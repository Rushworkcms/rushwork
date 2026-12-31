//! Every setting is read and checked once, at start. A wrong one stops the server.

use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
};

use anyhow::{Context, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ipnet::IpNet;
use lettre::message::Mailbox;
use secrecy::{ExposeSecret, SecretBox, SecretString};
use url::{Host, Url};

use crate::{
    modules::{auth::domain::provider::Provider, usage::dto::Own},
    storage::StorageSettings,
};

pub type Key = SecretBox<[u8; 32]>;

pub const GB: i64 = 1024 * 1024 * 1024;
const MOST_SCANNED_MB: u64 = 2000;

#[derive(Debug)]
pub struct Settings {
    pub public_url: Url,
    pub listen: SocketAddr,
    pub database_url: SecretString,
    /// The same database with the role that cannot read a single account table.
    pub delivery_url: SecretString,
    pub redis_url: Option<SecretString>,
    pub password_key: Key,
    /// The key before the current one, while passwords move to the new one at each sign-in.
    pub password_key_old: Option<Key>,
    pub two_step_key: Key,
    pub signing_key: Key,
    /// Only these may say who the client is.
    pub trusted_proxies: Vec<IpNet>,
    /// Private networks that webhooks may reach.
    pub webhook_networks: Vec<IpNet>,
    pub registration: Registration,
    /// Otherwise only the server owner and people whose role lets others in need two-step codes.
    pub two_step_for_everyone: bool,
    pub session_idle_minutes: i32,
    pub session_total_hours: i32,
    /// `None` when switched off.
    pub leak_check_url: Option<Url>,
    /// Asked for the DNS records that prove a website. They see its hostname.
    pub dns_resolvers: Vec<IpAddr>,
    pub password_memory_mib: u32,
    pub password_slots: usize,
    /// Who else can say who somebody is. Empty unless the owner of the server registered it there.
    pub providers: Vec<ProviderSettings>,
    /// Without it there are no uploads.
    pub storage: Option<StorageSettings>,
    /// Host and port of clamd. With it, no file is ready before it was found clean.
    pub scanner: Option<String>,
    /// The service that looks into videos and sounds. Without it they have no still picture and no duration.
    pub probe: Option<Url>,
    pub limits: Limits,
}

/// How far one project may go, unless the owner of the server chose something else for it.
#[derive(Clone, Debug)]
pub struct Limits {
    pub websites: i32,
    /// Working ones.
    pub keys: i32,
    /// `None` for no limit.
    pub bytes: Option<i64>,
    /// Requests of all keys together.
    pub per_minute: i32,
    /// Work of the worker at the same time.
    pub jobs: i32,
}

impl Limits {
    fn read(get: &dyn Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let gigabytes = "PROJECT_MAX_STORAGE_GB";
        Ok(Self {
            websites: number(get, "PROJECT_MAX_WEBSITES", 20, 1, 500)?,
            keys: number(get, "PROJECT_MAX_KEYS", 50, 1, 500)?,
            bytes: optional(get, gigabytes)
                .map(|_| number(get, gigabytes, 1, 1, 1_000_000))
                .transpose()?
                .map(|gb: i64| gb * GB),
            per_minute: number(get, "PROJECT_MAX_PER_MINUTE", 6000, 1, 1_000_000)?,
            jobs: number(get, "PROJECT_MAX_JOBS", 4, 1, 100)?,
        })
    }

    pub fn shown(&self) -> Own {
        Own {
            websites: Some(self.websites),
            keys: Some(self.keys),
            storage_gb: self.bytes.and_then(|bytes| i32::try_from(bytes / GB).ok()),
            per_minute: Some(self.per_minute),
            jobs: Some(self.jobs),
        }
    }
}

#[derive(Debug)]
pub struct ProviderSettings {
    pub provider: Provider,
    pub client_id: String,
    pub client_secret: SecretString,
    /// Only for Microsoft: the ID of one organization, or a word for several.
    pub tenant: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registration {
    Invite,
    Open,
    Closed,
}

impl Settings {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::read(&|name| std::env::var(name).ok())
    }

    pub fn read(get: &dyn Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let settings = Self {
            public_url: public_url(&required(get, "RUSHWORK_PUBLIC_URL")?)?,
            listen: optional(get, "RUSHWORK_LISTEN")
                .unwrap_or_else(|| "127.0.0.1:8000".into())
                .parse()
                .context("RUSHWORK_LISTEN must be an address and a port, like 127.0.0.1:8000")?,
            database_url: required(get, "DATABASE_URL")?.into(),
            delivery_url: required(get, "DATABASE_DELIVERY_URL")?.into(),
            redis_url: optional(get, "REDIS_URL").map(Into::into),
            password_key: key(get, "RUSHWORK_PASSWORD_KEY")?,
            password_key_old: optional(get, "RUSHWORK_PASSWORD_KEY_OLD")
                .map(|_| key(get, "RUSHWORK_PASSWORD_KEY_OLD"))
                .transpose()?,
            two_step_key: key(get, "RUSHWORK_TWO_STEP_KEY")?,
            signing_key: key(get, "RUSHWORK_SIGNING_KEY")?,
            trusted_proxies: networks(get, "TRUSTED_PROXIES")?,
            webhook_networks: networks(get, "WEBHOOK_ALLOWED_NETWORKS")?,
            registration: match optional(get, "REGISTRATION_MODE").as_deref() {
                None | Some("invite") => Registration::Invite,
                Some("open") => Registration::Open,
                Some("closed") => Registration::Closed,
                Some(_) => bail!("REGISTRATION_MODE must be invite, open or closed"),
            },
            two_step_for_everyone: match optional(get, "TWO_STEP_CODES").as_deref() {
                None | Some("roles") => false,
                Some("everyone") => true,
                Some(_) => bail!("TWO_STEP_CODES must be roles or everyone"),
            },
            session_idle_minutes: number(get, "SESSION_IDLE_MINUTES", 60, 5, 30 * 24 * 60)?,
            session_total_hours: number(get, "SESSION_TOTAL_HOURS", 24, 1, 30 * 24)?,
            leak_check_url: leak_check_url(optional(get, "LEAK_CHECK_URL"))?,
            dns_resolvers: resolvers(
                &optional(get, "DNS_RESOLVERS").unwrap_or_else(|| "1.1.1.1, 9.9.9.9".into()),
            )?,
            password_memory_mib: number(get, "PASSWORD_MEMORY_MIB", 19, 19, 1024)?,
            password_slots: number(get, "PASSWORD_SLOTS", cores(), 1, 256)?,
            providers: providers(get)?,
            storage: storage(get)?,
            scanner: scanner(get)?,
            probe: probe(get)?,
            limits: Limits::read(get)?,
        };
        ensure!(
            settings.storage.as_ref().is_none_or(|storage| {
                Url::parse(&storage.media_url)
                    .is_ok_and(|media| media.origin() != settings.public_url.origin())
            }),
            "MEDIA_URL needs another hostname than RUSHWORK_PUBLIC_URL, so an uploaded file never runs next to the Studio"
        );

        let [a, b, c] = [
            &settings.password_key,
            &settings.two_step_key,
            &settings.signing_key,
        ]
        .map(|key| key.expose_secret());
        ensure!(
            a != b && b != c && a != c,
            "The three RUSHWORK_*_KEY values must all be different"
        );
        Ok(settings)
    }
}

/// Read by the worker only, so the server that strangers reach does not hold the email password.
#[derive(Debug)]
pub struct MailSettings {
    pub smtp_url: SecretString,
    pub from: Mailbox,
}

impl MailSettings {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::read(&|name| std::env::var(name).ok())
    }

    pub fn read(get: &dyn Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let text = required(get, "SMTP_URL")?;
        // The parser's own error can repeat the password, so it is left out.
        let url = Url::parse(&text)
            .ok()
            .context("SMTP_URL is not a valid address")?;
        let encrypted = url.scheme() == "smtps"
            || (url.scheme() == "smtp"
                && url
                    .query_pairs()
                    .any(|(name, value)| name == "tls" && value == "required"));
        ensure!(
            encrypted || (url.scheme() == "smtp" && this_computer(&url)),
            "SMTP_URL must start with smtps://, or end with ?tls=required. Plain smtp works only on localhost"
        );
        Ok(Self {
            smtp_url: text.into(),
            from: required(get, "MAIL_FROM")?
                .parse()
                .ok()
                .context("MAIL_FROM must be an address, like Rushwork <cms@example.com>")?,
        })
    }
}

pub fn migration_url() -> anyhow::Result<SecretString> {
    Ok(required(&|name| std::env::var(name).ok(), "DATABASE_MIGRATION_URL")?.into())
}

/// For `rushwork probe`, which has none of the other settings: where it listens, its own folder, and the largest file.
pub fn probe_service() -> anyhow::Result<(SocketAddr, PathBuf, u64)> {
    let get = |name: &str| std::env::var(name).ok();
    let listen = required(&get, "RUSHWORK_LISTEN")?;
    let listen = listen
        .parse()
        .context("RUSHWORK_LISTEN must be an address and a port, like 0.0.0.0:8090")?;
    let folder = required(&get, "PROBE_FOLDER")?.into();
    let most: u64 = number(&get, "MEDIA_MAX_MB", 100, 1, 5000)?;
    Ok((listen, folder, most * 1024 * 1024))
}

fn optional(get: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    get(name)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn required(get: &dyn Fn(&str) -> Option<String>, name: &str) -> anyhow::Result<String> {
    optional(get, name).with_context(|| format!("{name} is not set"))
}

fn public_url(text: &str) -> anyhow::Result<Url> {
    let url = Url::parse(text).context("RUSHWORK_PUBLIC_URL is not a valid address")?;
    ensure!(url.host().is_some(), "RUSHWORK_PUBLIC_URL has no host name");
    ensure!(
        url.scheme() == "https" || (url.scheme() == "http" && this_computer(&url)),
        "RUSHWORK_PUBLIC_URL must start with https://. Plain http works only on localhost"
    );
    ensure!(
        url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "RUSHWORK_PUBLIC_URL must be only the address, like https://cms.example.com"
    );
    Ok(url)
}

fn this_computer(url: &Url) -> bool {
    match url.host() {
        // Schemes like smtp do not get their IP addresses recognized by the parser.
        Some(Host::Domain(name)) => {
            name == "localhost"
                || name
                    .parse::<IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        }
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

fn providers(get: &dyn Fn(&str) -> Option<String>) -> anyhow::Result<Vec<ProviderSettings>> {
    let mut found = Vec::new();
    for (provider, id, secret) in [
        (Provider::Google, "GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET"),
        (
            Provider::Microsoft,
            "MICROSOFT_CLIENT_ID",
            "MICROSOFT_CLIENT_SECRET",
        ),
        (Provider::Github, "GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET"),
    ] {
        match (optional(get, id), optional(get, secret)) {
            (None, None) => {}
            (Some(client_id), Some(client_secret)) => found.push(ProviderSettings {
                provider,
                client_id,
                client_secret: client_secret.into(),
                tenant: tenant(optional(get, "MICROSOFT_TENANT"))?,
            }),
            _ => bail!("{id} and {secret} belong together. Set both, or none"),
        }
    }
    Ok(found)
}

fn tenant(text: Option<String>) -> anyhow::Result<String> {
    let text = text.unwrap_or_else(|| "common".into()).to_lowercase();
    ensure!(
        matches!(text.as_str(), "common" | "organizations" | "consumers")
            || uuid::Uuid::parse_str(&text).is_ok_and(|id| id.to_string() == text),
        "MICROSOFT_TENANT must be the ID of your organization, or common, organizations or consumers"
    );
    Ok(text)
}

fn scanner(get: &dyn Fn(&str) -> Option<String>) -> anyhow::Result<Option<String>> {
    let Some(address) = optional(get, "CLAMAV_ADDRESS") else {
        return Ok(None);
    };
    let parts = address.rsplit_once(':');
    ensure!(
        parts.is_some_and(|(host, port)| !host.is_empty()
            && !host.contains('/')
            && port.parse::<u16>().is_ok_and(|port| port > 0)),
        "CLAMAV_ADDRESS must be a host and a port, like clamav:3310"
    );
    Ok(Some(address))
}

fn probe(get: &dyn Fn(&str) -> Option<String>) -> anyhow::Result<Option<Url>> {
    let Some(address) = optional(get, "PROBE_URL") else {
        return Ok(None);
    };
    let url = Url::parse(&address).context("PROBE_URL is not a valid address")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.path() == "/"
            && url.query().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "PROBE_URL must be only an address, like http://probe:8090"
    );
    Ok(Some(url))
}

/// All of it, or nothing. Half a storage would fail at the first upload.
fn storage(get: &dyn Fn(&str) -> Option<String>) -> anyhow::Result<Option<StorageSettings>> {
    if optional(get, "STORAGE_URL").is_none() {
        for name in ["STORAGE_KEY_ID", "STORAGE_SECRET_KEY", "MEDIA_URL"] {
            ensure!(
                optional(get, name).is_none(),
                "{name} is set, but STORAGE_URL is not"
            );
        }
        return Ok(None);
    }
    let address = |name: &str| {
        let url = Url::parse(&required(get, name)?)
            .with_context(|| format!("{name} is not a valid address"))?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.query().is_none()
                && url.fragment().is_none()
                && url.username().is_empty()
                && url.password().is_none(),
            "{name} must be only an address, like https://storage.example.com"
        );
        Ok(url)
    };
    let url = address("STORAGE_URL")?;
    let upload_url = match optional(get, "STORAGE_UPLOAD_URL") {
        Some(_) => address("STORAGE_UPLOAD_URL")?,
        None => url.clone(),
    };
    let media_url = address("MEDIA_URL")?;
    for (name, url) in [
        ("STORAGE_UPLOAD_URL", &upload_url),
        ("MEDIA_URL", &media_url),
    ] {
        ensure!(
            url.scheme() == "https" || this_computer(url),
            "{name} is opened by browsers, so it must start with https://. Plain http works only on localhost. Without STORAGE_UPLOAD_URL, STORAGE_URL is used"
        );
    }
    for (name, url) in [("STORAGE_URL", &url), ("STORAGE_UPLOAD_URL", &upload_url)] {
        ensure!(url.path() == "/", "{name} must have no path");
    }
    let bucket = |name: &str, normal: &str| {
        let bucket = optional(get, name).unwrap_or_else(|| normal.to_owned());
        ensure!(
            (3..=63).contains(&bucket.len())
                && bucket
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'),
            "{name} must have 3 to 63 small letters, digits and hyphens"
        );
        Ok(bucket)
    };
    let uploads = bucket("STORAGE_UPLOAD_BUCKET", "rushwork-uploads")?;
    let private = bucket("STORAGE_PRIVATE_BUCKET", "rushwork-private")?;
    let media = bucket("STORAGE_MEDIA_BUCKET", "rushwork-media")?;
    ensure!(
        uploads != media && private != media && uploads != private,
        "STORAGE_UPLOAD_BUCKET, STORAGE_PRIVATE_BUCKET and STORAGE_MEDIA_BUCKET must differ. Only checked files that somebody made public may be public"
    );
    // One request can send at most 5 GB.
    let most: u64 = number(get, "MEDIA_MAX_MB", 100, 1, 5000)?;
    ensure!(
        most <= MOST_SCANNED_MB || optional(get, "CLAMAV_ADDRESS").is_none(),
        "MEDIA_MAX_MB can be at most {MOST_SCANNED_MB} together with CLAMAV_ADDRESS. ClamAV does not look into larger files"
    );
    Ok(Some(StorageSettings {
        url,
        upload_url,
        region: optional(get, "STORAGE_REGION").unwrap_or_else(|| "us-east-1".into()),
        key_id: required(get, "STORAGE_KEY_ID")?,
        secret: required(get, "STORAGE_SECRET_KEY")?.into(),
        uploads,
        private,
        media,
        media_url: media_url.as_str().trim_end_matches('/').to_owned(),
        most_bytes: most * 1024 * 1024,
    }))
}

fn networks(
    get: &dyn Fn(&str) -> Option<String>,
    name: &'static str,
) -> anyhow::Result<Vec<IpNet>> {
    optional(get, name)
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let network = part
                .parse::<IpNet>()
                .or_else(|_| part.parse::<IpAddr>().map(IpNet::from));
            let network = network.with_context(|| {
                format!("{name} must be addresses, like 10.0.0.2 or 10.0.0.0/24")
            })?;
            ensure!(
                network.prefix_len() > 0,
                "{name} cannot be every address there is"
            );
            Ok(network)
        })
        .collect()
}

fn resolvers(text: &str) -> anyhow::Result<Vec<IpAddr>> {
    let mut addresses = text
        .split(',')
        .map(|part| part.trim().parse::<IpAddr>())
        .collect::<Result<Vec<_>, _>>()
        .context("DNS_RESOLVERS must be IP addresses, like 1.1.1.1, 9.9.9.9")?;
    addresses.dedup();
    ensure!(
        addresses.len() >= 2,
        "DNS_RESOLVERS needs at least two different addresses, so one that lies is noticed"
    );
    Ok(addresses)
}

fn leak_check_url(text: Option<String>) -> anyhow::Result<Option<Url>> {
    let text = match text.as_deref() {
        Some("off") => return Ok(None),
        Some(text) => format!("{}/", text.trim_end_matches('/')),
        None => "https://api.pwnedpasswords.com/range/".to_owned(),
    };
    let url = Url::parse(&text).context("LEAK_CHECK_URL must be an address or off")?;
    ensure!(
        matches!(url.scheme(), "http" | "https") && url.has_host(),
        "LEAK_CHECK_URL must start with https:// or http://"
    );
    Ok(Some(url))
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, |cores| cores.get().min(256))
}

fn number<T: std::str::FromStr + PartialOrd + std::fmt::Display>(
    get: &dyn Fn(&str) -> Option<String>,
    name: &str,
    normal: T,
    least: T,
    most: T,
) -> anyhow::Result<T> {
    let value = match optional(get, name) {
        Some(text) => text.parse().ok(),
        None => Some(normal),
    };
    value
        .filter(|value| (&least..=&most).contains(&value))
        .with_context(|| format!("{name} must be a number from {least} to {most}"))
}

/// The error never repeats the value.
fn key(get: &dyn Fn(&str) -> Option<String>, name: &str) -> anyhow::Result<Key> {
    let help = || {
        format!(
            "{name} must be 32 random bytes in base64. Create one with: openssl rand -base64 32"
        )
    };
    let bytes: [u8; 32] = STANDARD
        .decode(required(get, name)?)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .with_context(help)?;

    // 32 random bytes hold about 30 different values. Typed or repeated text holds far fewer.
    let different = bytes.iter().collect::<std::collections::HashSet<_>>().len();
    ensure!(
        different >= 20 && !bytes.iter().all(u8::is_ascii_graphic),
        help()
    );
    Ok(SecretBox::new(Box::new(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn random(seed: u8) -> String {
        STANDARD.encode(std::array::from_fn::<u8, 32, _>(|i| {
            (i as u8).wrapping_mul(37).wrapping_add(seed)
        }))
    }

    fn read(change: &[(&str, &str)]) -> anyhow::Result<Settings> {
        let mut values = std::collections::HashMap::from([
            (
                "RUSHWORK_PUBLIC_URL".to_owned(),
                "https://cms.example.com".to_owned(),
            ),
            (
                "DATABASE_URL".to_owned(),
                "postgres://rushwork_app:marked-secret@localhost/rushwork".to_owned(),
            ),
            (
                "DATABASE_DELIVERY_URL".to_owned(),
                "postgres://rushwork_delivery:marked-secret@localhost/rushwork".to_owned(),
            ),
            ("RUSHWORK_PASSWORD_KEY".to_owned(), random(1)),
            ("RUSHWORK_TWO_STEP_KEY".to_owned(), random(2)),
            ("RUSHWORK_SIGNING_KEY".to_owned(), random(3)),
        ]);
        for (name, value) in change {
            values.insert((*name).to_owned(), (*value).to_owned());
        }
        Settings::read(&|name| values.get(name).cloned())
    }

    #[test]
    fn accepts_good_settings() {
        assert_eq!(read(&[]).unwrap().listen.port(), 8000);
        for url in [
            "http://localhost:3000",
            "http://127.0.0.1:3000",
            "http://[::1]:3000",
        ] {
            read(&[("RUSHWORK_PUBLIC_URL", url)]).unwrap();
        }
    }

    #[test]
    fn refuses_an_unsafe_public_url() {
        for url in [
            "",
            "cms.example.com",
            "http://cms.example.com",
            "http://localhost.example.com",
            "ftp://localhost",
            "https://cms.example.com/admin",
            "https://user:pass@cms.example.com",
            "https://cms.example.com/?a=b",
        ] {
            assert!(read(&[("RUSHWORK_PUBLIC_URL", url)]).is_err(), "{url}");
        }
    }

    #[test]
    fn refuses_weak_keys_without_repeating_them() {
        let typed = STANDARD.encode("this-is-my-own-typed-32-byte-key");
        let zeros = STANDARD.encode([0; 32]);
        let short = STANDARD.encode([7, 99, 3]);
        for value in ["", "change-me", &typed, &zeros, &short] {
            let error = format!(
                "{:#}",
                read(&[("RUSHWORK_PASSWORD_KEY", value)]).unwrap_err()
            );
            assert!(error.contains("RUSHWORK_PASSWORD_KEY"), "{error}");
            assert!(value.is_empty() || !error.contains(value), "{error}");
        }
    }

    #[test]
    fn refuses_one_key_used_twice() {
        assert!(read(&[("RUSHWORK_SIGNING_KEY", &random(1))]).is_err());
    }

    #[test]
    fn refuses_values_that_weaken_the_server() {
        for (name, value) in [
            ("TRUSTED_PROXIES", "0.0.0.0/0"),
            ("TRUSTED_PROXIES", "proxy"),
            ("WEBHOOK_ALLOWED_NETWORKS", "::/0"),
            ("REGISTRATION_MODE", "yes"),
            ("SESSION_TOTAL_HOURS", "721"),
            ("SESSION_IDLE_MINUTES", "0"),
            ("PASSWORD_MEMORY_MIB", "4"),
            ("PASSWORD_SLOTS", "0"),
            ("LEAK_CHECK_URL", "file:///etc"),
            ("DNS_RESOLVERS", "1.1.1.1"),
            ("DNS_RESOLVERS", "1.1.1.1, 1.1.1.1"),
            ("DNS_RESOLVERS", "one.one.one.one"),
            ("GOOGLE_CLIENT_ID", "only-the-id"),
            ("GITHUB_CLIENT_SECRET", "only-the-secret"),
        ] {
            let error = read(&[(name, value)]).unwrap_err().to_string();
            assert!(error.contains(name), "{name}={value}: {error}");
        }
        let settings = read(&[
            ("TRUSTED_PROXIES", "10.0.0.2, fd00::/8"),
            ("LEAK_CHECK_URL", "off"),
        ])
        .unwrap();
        assert_eq!(settings.trusted_proxies.len(), 2);
        assert!(settings.leak_check_url.is_none());
    }

    #[test]
    fn email_must_travel_encrypted() {
        let mail = |url: &str| {
            let url = url.to_owned();
            MailSettings::read(&move |name| match name {
                "SMTP_URL" => Some(url.clone()),
                _ => Some("Rushwork <cms@example.com>".to_owned()),
            })
        };
        for good in [
            "smtps://user:pass@mail.example.com",
            "smtp://user:pass@mail.example.com:587?tls=required",
            "smtp://localhost:1025",
            "smtp://127.0.0.1:1025",
        ] {
            mail(good).unwrap();
        }
        for wrong in [
            "smtp://user:marked-secret@mail.example.com",
            "smtp://user:marked-secret@mail.example.com?tls=opportunistic",
            "https://user:marked-secret@mail.example.com",
        ] {
            let error = format!("{:#}", mail(wrong).unwrap_err());
            assert!(!error.contains("marked-secret"), "{error}");
        }
    }

    #[test]
    fn debug_output_hides_secrets() {
        let text = format!("{:?}", read(&[]).unwrap());
        assert!(
            !text.contains("marked-secret") && !text.contains(&random(1)),
            "{text}"
        );
    }
}
