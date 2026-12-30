//! The object storage, over the S3 protocol. Requests are signed here with Signature Version 4,
//! which is short enough that no SDK is needed: https://docs.aws.amazon.com/AmazonS3/latest/API/sig-v4-authenticating-requests.html

use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use reqwest::{Client, Method, Response, StatusCode, redirect::Policy};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, macros::format_description};
use url::Url;

const UNSIGNED: &str = "UNSIGNED-PAYLOAD";
/// The lane for slow work counts with this. See `Lane::minutes`.
const PATIENCE: Duration = Duration::from_secs(100);

#[derive(Debug)]
pub struct StorageSettings {
    /// Where the server and the worker reach the storage.
    pub url: Url,
    /// Where browsers reach it to upload.
    pub upload_url: Url,
    pub region: String,
    pub key_id: String,
    pub secret: SecretString,
    /// Holds what nobody has checked yet. Never public.
    pub uploads: String,
    /// Holds checked files. Everyone who knows an address may read it.
    pub media: String,
    /// Where websites read the files, without a slash at the end.
    pub media_url: String,
    pub most_bytes: u64,
}

pub struct Storage {
    pub settings: StorageSettings,
    client: Client,
}

/// What went wrong, without addresses or keys, so it can be logged.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("There is no such file in the storage")]
    Missing,
    #[error("The storage answered with status {0}")]
    Status(u16),
    #[error("The storage did not answer")]
    NoAnswer,
}

pub struct File {
    pub bytes: Vec<u8>,
    /// The size of the whole file, also when only a part was asked for.
    pub total: u64,
}

fn encode(text: &str, keep_slash: bool) -> String {
    let mut done = String::with_capacity(text.len());
    for byte in text.bytes() {
        let plain = byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
        if plain || (keep_slash && byte == b'/') {
            done.push(char::from(byte));
        } else {
            done.push_str(&format!("%{byte:02X}"));
        }
    }
    done
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mac(key: &[u8], text: &str) -> Vec<u8> {
    // A key of any length is fine for HMAC, so this never fails.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else {
        return Vec::new();
    };
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

struct Request<'a> {
    method: &'a str,
    path: &'a str,
    query: Vec<(&'a str, String)>,
    /// In small letters. `host` is always one of them.
    headers: Vec<(&'a str, String)>,
    payload: &'a str,
    at: OffsetDateTime,
}

struct Signed {
    signature: String,
    scope: String,
    names: String,
    query: String,
}

fn moment(at: OffsetDateTime) -> String {
    let format = format_description!("[year][month][day]T[hour][minute][second]Z");
    at.format(format).unwrap_or_default()
}

fn scope(at: OffsetDateTime, region: &str) -> String {
    let day: String = moment(at).chars().take(8).collect();
    format!("{day}/{region}/s3/aws4_request")
}

fn sign(mut request: Request<'_>, region: &str, secret: &SecretString) -> Signed {
    request.headers.sort_unstable();
    request.query.sort_unstable();
    let names: Vec<_> = request.headers.iter().map(|(name, _)| *name).collect();
    let names = names.join(";");
    let query: Vec<_> = request
        .query
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name, false), encode(value, false)))
        .collect();
    let query = query.join("&");
    let mut headers = String::new();
    for (name, value) in &request.headers {
        headers.push_str(&format!("{name}:{}\n", value.trim()));
    }
    let whole = format!(
        "{}\n{}\n{query}\n{headers}\n{names}\n{}",
        request.method,
        encode(request.path, true),
        request.payload
    );
    let scope = scope(request.at, region);
    let text = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        moment(request.at),
        hex(&Sha256::digest(whole))
    );
    let first = format!("AWS4{}", secret.expose_secret()).into_bytes();
    let key = scope.split('/').fold(first, |key, part| mac(&key, part));
    Signed {
        signature: hex(&mac(&key, &text)),
        scope,
        names,
        query,
    }
}

fn host(url: &Url) -> String {
    let name = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{name}:{port}"),
        None => name.to_owned(),
    }
}

impl Storage {
    pub fn new(settings: StorageSettings) -> anyhow::Result<Self> {
        let client = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(PATIENCE)
            .build()?;
        Ok(Self { settings, client })
    }

    /// An address that takes exactly this many bytes, for 15 minutes. It can be used more than once until then,
    /// so what it holds counts only after the worker has copied and checked it.
    pub fn upload_address(&self, key: &str, bytes: u64, at: OffsetDateTime) -> String {
        let settings = &self.settings;
        let path = format!("/{}/{key}", settings.uploads);
        let query = vec![
            ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned()),
            (
                "X-Amz-Credential",
                format!("{}/{}", settings.key_id, scope(at, &settings.region)),
            ),
            ("X-Amz-Date", moment(at)),
            ("X-Amz-Expires", "900".to_owned()),
            ("X-Amz-SignedHeaders", "content-length;host".to_owned()),
        ];
        let signed = sign(
            Request {
                method: "PUT",
                path: &path,
                query,
                headers: vec![
                    ("content-length", bytes.to_string()),
                    ("host", host(&settings.upload_url)),
                ],
                payload: UNSIGNED,
                at,
            },
            &settings.region,
            &settings.secret,
        );
        format!(
            "{}{}?{}&X-Amz-Signature={}",
            settings.upload_url.as_str().trim_end_matches('/'),
            encode(&path, true),
            signed.query,
            signed.signature
        )
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: Vec<(&str, String)>,
        extra: Vec<(&str, String)>,
        body: Vec<u8>,
    ) -> Result<Response, Refusal> {
        let settings = &self.settings;
        let at = OffsetDateTime::now_utc();
        let payload = hex(&Sha256::digest(&body));
        let mut headers = extra.clone();
        headers.push(("host", host(&settings.url)));
        headers.push(("x-amz-content-sha256", payload.clone()));
        headers.push(("x-amz-date", moment(at)));
        let signed = sign(
            Request {
                method: method.as_str(),
                path,
                query,
                headers,
                payload: &payload,
                at,
            },
            &settings.region,
            &settings.secret,
        );
        let mut address = settings.url.clone();
        address.set_path(&encode(path, true));
        address.set_query((!signed.query.is_empty()).then_some(&signed.query));
        let mut request = self.client.request(method, address);
        for (name, value) in extra {
            request = request.header(name, value);
        }
        let answer = request
            .header("x-amz-content-sha256", payload)
            .header("x-amz-date", moment(at))
            .header(
                "authorization",
                format!(
                    "AWS4-HMAC-SHA256 Credential={}/{},SignedHeaders={},Signature={}",
                    settings.key_id, signed.scope, signed.names, signed.signature
                ),
            )
            .body(body)
            .send()
            .await
            .map_err(|_| Refusal::NoAnswer)?;
        match answer.status() {
            status if status.is_success() => Ok(answer),
            StatusCode::NOT_FOUND => Err(Refusal::Missing),
            status => Err(Refusal::Status(status.as_u16())),
        }
    }

    /// Reads at most this many bytes from the start.
    pub async fn read(&self, bucket: &str, key: &str, most: u64) -> Result<File, Refusal> {
        let range = vec![("range", format!("bytes=0-{}", most.saturating_sub(1)))];
        let path = format!("/{bucket}/{key}");
        let mut answer = self.send(Method::GET, &path, vec![], range, vec![]).await?;
        // "bytes 0-63/12345", or no such header when the storage sends everything.
        let total = answer
            .headers()
            .get("content-range")
            .and_then(|range| range.to_str().ok()?.rsplit('/').next()?.parse().ok())
            .or(answer.content_length())
            .ok_or(Refusal::NoAnswer)?;
        let most = usize::try_from(most).unwrap_or(usize::MAX);
        let mut bytes = Vec::new();
        while bytes.len() < most {
            match answer.chunk().await.map_err(|_| Refusal::NoAnswer)? {
                Some(chunk) => bytes.extend_from_slice(&chunk),
                None => break,
            }
        }
        bytes.truncate(most);
        Ok(File { bytes, total })
    }

    fn about(content_type: &str, download: bool) -> Vec<(&'static str, String)> {
        let shown = if download { "attachment" } else { "inline" };
        vec![
            // The address of a file never gets another content.
            (
                "cache-control",
                "public, max-age=31536000, immutable".to_owned(),
            ),
            ("content-disposition", shown.to_owned()),
            ("content-type", content_type.to_owned()),
        ]
    }

    pub async fn publish(
        &self,
        key: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<(), Refusal> {
        let path = format!("/{}/{key}", self.settings.media);
        let headers = Self::about(content_type, false);
        self.send(Method::PUT, &path, vec![], headers, bytes)
            .await?;
        Ok(())
    }

    /// Copies an upload to the public bucket without reading it here.
    pub async fn copy(
        &self,
        from: &str,
        to: &str,
        content_type: &str,
        download: bool,
    ) -> Result<(), Refusal> {
        let mut headers = Self::about(content_type, download);
        let source = format!("/{}/{from}", self.settings.uploads);
        headers.push(("x-amz-copy-source", encode(&source, true)));
        headers.push(("x-amz-metadata-directive", "REPLACE".to_owned()));
        let path = format!("/{}/{to}", self.settings.media);
        let answer = self
            .send(Method::PUT, &path, vec![], headers, vec![])
            .await?;
        // A copy can fail after the status was sent. Then the answer holds an error.
        let text = answer.text().await.map_err(|_| Refusal::NoAnswer)?;
        if text.contains("<Error>") {
            return Err(Refusal::Status(500));
        }
        Ok(())
    }

    /// Something that is gone already is fine.
    pub async fn delete(&self, bucket: &str, key: &str) -> Result<(), Refusal> {
        let path = format!("/{bucket}/{key}");
        match self
            .send(Method::DELETE, &path, vec![], vec![], vec![])
            .await
        {
            Ok(_) | Err(Refusal::Missing) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// For `rushwork storage`. Creates both buckets and their rules. Returns what the storage did not accept.
    pub async fn prepare(&self, studio: &Url) -> Result<Vec<&'static str>, Refusal> {
        let settings = &self.settings;
        for bucket in [&settings.uploads, &settings.media] {
            let made = self
                .send(Method::PUT, &format!("/{bucket}"), vec![], vec![], vec![])
                .await;
            // 409: the bucket is there already.
            if !matches!(made, Ok(_) | Err(Refusal::Status(409))) {
                made?;
            }
        }
        let origin = studio.origin().ascii_serialization();
        let cors = format!(
            "<CORSConfiguration xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><CORSRule><AllowedOrigin>{origin}</AllowedOrigin><AllowedMethod>PUT</AllowedMethod><AllowedHeader>content-type</AllowedHeader><MaxAgeSeconds>3600</MaxAgeSeconds></CORSRule></CORSConfiguration>"
        );
        let policy = serde_json::json!({
            "Version": "2012-10-17",
            "Statement": [{
                "Effect": "Allow",
                "Principal": "*",
                "Action": "s3:GetObject",
                "Resource": format!("arn:aws:s3:::{}/*", settings.media),
            }],
        });
        let rules = [
            (&settings.uploads, "cors", cors),
            (&settings.media, "policy", policy.to_string()),
        ];
        let mut refused = Vec::new();
        for (bucket, rule, text) in rules {
            let path = format!("/{bucket}");
            let body = text.into_bytes();
            // Amazon wants a checksum for these two.
            let sum = {
                use base64::{Engine, engine::general_purpose::STANDARD};
                STANDARD.encode(Sha256::digest(&body))
            };
            let headers = vec![("x-amz-checksum-sha256", sum)];
            let query = vec![(rule, String::new())];
            match self.send(Method::PUT, &path, query, headers, body).await {
                Ok(_) => {}
                Err(Refusal::NoAnswer) => return Err(Refusal::NoAnswer),
                Err(_) => refused.push(rule),
            }
        }
        Ok(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    /// The examples that Amazon published, with its example key.
    fn example(
        method: &str,
        path: &str,
        query: Vec<(&str, String)>,
        extra: &[(&'static str, &str)],
        payload: &str,
    ) -> String {
        let mut headers = vec![("host", "examplebucket.s3.amazonaws.com".to_owned())];
        headers.extend(
            extra
                .iter()
                .map(|(name, value)| (*name, (*value).to_owned())),
        );
        let request = Request {
            method,
            path,
            query,
            headers,
            payload,
            at: datetime!(2013-05-24 0:00 UTC),
        };
        let secret = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned().into();
        sign(request, "us-east-1", &secret).signature
    }

    #[test]
    fn signs_like_the_published_examples() {
        let date = ("x-amz-date", "20130524T000000Z");
        let empty = ("x-amz-content-sha256", EMPTY);
        assert_eq!(
            example(
                "GET",
                "/test.txt",
                vec![],
                &[("range", "bytes=0-9"), empty, date],
                EMPTY
            ),
            "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
        let body = "44ce7dd67c959e0d3524ffac1771dfbba87d2b6b4b4e99e42034a8b803f8b072";
        let put = [
            ("date", "Fri, 24 May 2013 00:00:00 GMT"),
            ("x-amz-content-sha256", body),
            date,
            ("x-amz-storage-class", "REDUCED_REDUNDANCY"),
        ];
        assert_eq!(
            example("PUT", "/test$file.text", vec![], &put, body),
            "98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd"
        );
        let lifecycle = vec![("lifecycle", String::new())];
        assert_eq!(
            example("GET", "/", lifecycle, &[empty, date], EMPTY),
            "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543"
        );
        let presigned = vec![
            ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned()),
            (
                "X-Amz-Credential",
                "AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request".to_owned(),
            ),
            ("X-Amz-Date", "20130524T000000Z".to_owned()),
            ("X-Amz-Expires", "86400".to_owned()),
            ("X-Amz-SignedHeaders", "host".to_owned()),
        ];
        assert_eq!(
            example("GET", "/test.txt", presigned, &[], UNSIGNED),
            "aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"
        );
    }
}
