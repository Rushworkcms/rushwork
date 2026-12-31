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
/// The lane for slow work counts with these. See `Lane::minutes`.
const PATIENCE: Duration = Duration::from_secs(100);
/// For copying or reading a file of several gigabytes.
pub const LONG_PATIENCE: Duration = Duration::from_secs(8 * 60);

/// Larger files are sent in parts of this size, so a lost connection costs one part. The storage wants at least 5 MB.
pub const PART: u64 = 16 * 1024 * 1024;
pub const IN_PARTS_FROM: u64 = 4 * PART;

/// How long the address of a private file works at most. It stays the same for half of that, so browsers can keep the file.
const READ_SECONDS: i64 = 30 * 60;

#[derive(Debug)]
pub struct StorageSettings {
    /// Where the server and the worker reach the storage.
    pub url: Url,
    /// Where browsers reach it to upload, and to read private files.
    pub upload_url: Url,
    pub region: String,
    pub key_id: String,
    pub secret: SecretString,
    /// Holds what nobody has checked yet. Never public.
    pub uploads: String,
    /// Holds checked files that only the people in the project may open. Never public.
    pub private: String,
    /// Holds checked files. Everyone who knows an address may read it.
    pub media: String,
    /// Where websites read the files, without a slash at the end.
    pub media_url: String,
    pub most_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    /// What nobody has checked yet.
    Uploads,
    Private,
    Public,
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

/// The text between two tags of an answer. The storage escapes what stands there, and it goes back as it came.
fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{tag}>"))?;
    rest.split_once(&format!("</{tag}>"))
        .map(|(found, _)| found)
}

/// The header that makes a browser save a file under this name.
pub fn saved_as(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|letter| match letter {
            ' ' | '-' | '_' | '.' | '(' | ')' => letter,
            letter if letter.is_ascii_alphanumeric() => letter,
            _ => '_',
        })
        .collect();
    format!(
        "attachment; filename=\"{plain}\"; filename*=UTF-8''{}",
        encode(name, false)
    )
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

    fn bucket(&self, bucket: Bucket) -> &str {
        match bucket {
            Bucket::Uploads => &self.settings.uploads,
            Bucket::Private => &self.settings.private,
            Bucket::Public => &self.settings.media,
        }
    }

    fn path(&self, bucket: Bucket, key: &str) -> String {
        format!("/{}/{key}", self.bucket(bucket))
    }

    /// An address that a browser can use without a key of its own. Whoever has it can use it until its time is over.
    fn signed_address(
        &self,
        method: &str,
        path: &str,
        mut query: Vec<(&str, String)>,
        length: Option<u64>,
        (at, seconds): (OffsetDateTime, i64),
    ) -> String {
        let settings = &self.settings;
        let mut headers = vec![("host", host(&settings.upload_url))];
        headers.extend(length.map(|bytes| ("content-length", bytes.to_string())));
        let names = if length.is_some() {
            "content-length;host"
        } else {
            "host"
        };
        query.extend([
            ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned()),
            (
                "X-Amz-Credential",
                format!("{}/{}", settings.key_id, scope(at, &settings.region)),
            ),
            ("X-Amz-Date", moment(at)),
            ("X-Amz-Expires", seconds.to_string()),
            ("X-Amz-SignedHeaders", names.to_owned()),
        ]);
        let request = Request {
            method,
            path,
            query,
            headers,
            payload: UNSIGNED,
            at,
        };
        let signed = sign(request, &settings.region, &settings.secret);
        format!(
            "{}{}?{}&X-Amz-Signature={}",
            settings.upload_url.as_str().trim_end_matches('/'),
            encode(path, true),
            signed.query,
            signed.signature
        )
    }

    /// An address that takes exactly this many bytes, for 15 minutes. It can be used more than once until then,
    /// so what it holds counts only after the worker has copied and checked it.
    pub fn upload_address(&self, key: &str, bytes: u64, at: OffsetDateTime) -> String {
        let path = self.path(Bucket::Uploads, key);
        self.signed_address("PUT", &path, vec![], Some(bytes), (at, 900))
    }

    /// The same for one part of a large file.
    pub fn part_address(
        &self,
        key: &str,
        (upload, number): (&str, u64),
        bytes: u64,
        at: OffsetDateTime,
    ) -> String {
        let path = self.path(Bucket::Uploads, key);
        let query = vec![
            ("partNumber", number.to_string()),
            ("uploadId", upload.to_owned()),
        ];
        self.signed_address("PUT", &path, query, Some(bytes), (at, 900))
    }

    /// Where a browser reads a checked file. With a name, the browser saves it under that name.
    pub fn read_address(&self, bucket: Bucket, key: &str, save_as: Option<&str>) -> String {
        if let (Bucket::Public, None) = (bucket, save_as) {
            return format!("{}/{}", self.settings.media_url, encode(key, true));
        }
        let now = OffsetDateTime::now_utc();
        let half = READ_SECONDS / 2;
        let at = now - time::Duration::seconds(now.unix_timestamp().rem_euclid(half));
        let query = save_as
            .map(|name| ("response-content-disposition", saved_as(name)))
            .into_iter()
            .collect();
        let path = self.path(bucket, key);
        self.signed_address("GET", &path, query, None, (at, READ_SECONDS))
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: Vec<(&str, String)>,
        extra: Vec<(&str, String)>,
        body: Vec<u8>,
    ) -> Result<Response, Refusal> {
        self.send_within(PATIENCE, method, path, query, extra, body)
            .await
    }

    async fn send_within(
        &self,
        patience: Duration,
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
        let mut request = self.client.request(method, address).timeout(patience);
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
    pub async fn read(&self, bucket: Bucket, key: &str, most: u64) -> Result<File, Refusal> {
        self.part(bucket, key, 0, most).await
    }

    /// Reads at most this many bytes from a place on.
    pub async fn part(
        &self,
        bucket: Bucket,
        key: &str,
        from: u64,
        most: u64,
    ) -> Result<File, Refusal> {
        let last = from.saturating_add(most).saturating_sub(1);
        let range = vec![("range", format!("bytes={from}-{last}"))];
        let path = self.path(bucket, key);
        let mut answer = self.send(Method::GET, &path, vec![], range, vec![]).await?;
        // "bytes 0-63/12345", or no such header when the storage sends everything.
        let range = answer
            .headers()
            .get("content-range")
            .and_then(|range| range.to_str().ok()?.rsplit('/').next()?.parse().ok());
        if range.is_none() && from > 0 {
            return Err(Refusal::NoAnswer);
        }
        let total = range.or(answer.content_length()).ok_or(Refusal::NoAnswer)?;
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

    /// The whole file, piece by piece, so it never lies in memory as a whole.
    pub async fn open(&self, bucket: Bucket, key: &str) -> Result<Response, Refusal> {
        let path = self.path(bucket, key);
        self.send_within(LONG_PATIENCE, Method::GET, &path, vec![], vec![], vec![])
            .await
    }

    fn about(bucket: Bucket, content_type: &str, download: bool) -> Vec<(&'static str, String)> {
        let shown = if download { "attachment" } else { "inline" };
        // The address of a file never gets another content.
        let kept = match bucket {
            Bucket::Public => "public, max-age=31536000, immutable".to_owned(),
            _ => format!("private, max-age={READ_SECONDS}"),
        };
        vec![
            ("cache-control", kept),
            ("content-disposition", shown.to_owned()),
            ("content-type", content_type.to_owned()),
        ]
    }

    pub async fn save(
        &self,
        bucket: Bucket,
        key: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<(), Refusal> {
        let path = self.path(bucket, key);
        let headers = Self::about(bucket, content_type, false);
        self.send(Method::PUT, &path, vec![], headers, bytes)
            .await?;
        Ok(())
    }

    /// Copies a file to another bucket without reading it here.
    pub async fn copy(
        &self,
        (from, old): (Bucket, &str),
        (to, new): (Bucket, &str),
        content_type: &str,
        download: bool,
    ) -> Result<(), Refusal> {
        let mut headers = Self::about(to, content_type, download);
        headers.push(("x-amz-copy-source", encode(&self.path(from, old), true)));
        headers.push(("x-amz-metadata-directive", "REPLACE".to_owned()));
        let path = self.path(to, new);
        let answer = self
            .send_within(LONG_PATIENCE, Method::PUT, &path, vec![], headers, vec![])
            .await?;
        // A copy can fail after the status was sent. Then the answer holds an error.
        let text = answer.text().await.map_err(|_| Refusal::NoAnswer)?;
        if text.contains("<Error>") {
            return Err(Refusal::Status(500));
        }
        Ok(())
    }

    /// Something that is gone already is fine.
    pub async fn delete(&self, bucket: Bucket, key: &str) -> Result<(), Refusal> {
        let path = self.path(bucket, key);
        match self
            .send(Method::DELETE, &path, vec![], vec![], vec![])
            .await
        {
            Ok(_) | Err(Refusal::Missing) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Begins an upload in parts. Returns the storage's name for it.
    pub async fn start_parts(&self, key: &str) -> Result<String, Refusal> {
        let path = self.path(Bucket::Uploads, key);
        let query = vec![("uploads", String::new())];
        let answer = self
            .send(Method::POST, &path, query, vec![], vec![])
            .await?;
        let text = answer.text().await.map_err(|_| Refusal::NoAnswer)?;
        let name = between(&text, "UploadId").ok_or(Refusal::NoAnswer)?;
        Ok(name.to_owned())
    }

    /// Puts the parts together, if they are all there. The storage says which ones it has, and not the browser.
    /// `Missing` when a part is not there, or when they were put together before.
    pub async fn finish_parts(&self, key: &str, upload: &str, bytes: u64) -> Result<(), Refusal> {
        let path = self.path(Bucket::Uploads, key);
        let query = || vec![("uploadId", upload.to_owned())];
        let answer = self
            .send(Method::GET, &path, query(), vec![], vec![])
            .await?;
        let text = answer.text().await.map_err(|_| Refusal::NoAnswer)?;
        let mut parts = Vec::new();
        for part in text.split("<Part>").skip(1) {
            let number = |tag| between(part, tag).and_then(|text| text.parse::<u64>().ok());
            let (Some(place), Some(size)) = (number("PartNumber"), number("Size")) else {
                return Err(Refusal::NoAnswer);
            };
            let tag = between(part, "ETag").ok_or(Refusal::NoAnswer)?;
            parts.push((place, size, tag));
        }
        parts.sort_unstable();
        let in_order = parts.iter().zip(1..).all(|(part, place)| part.0 == place);
        let sum = parts
            .iter()
            .try_fold(0u64, |sum, part| sum.checked_add(part.1));
        if !in_order || sum != Some(bytes) {
            return Err(Refusal::Missing);
        }
        let mut body = "<CompleteMultipartUpload>".to_owned();
        for (place, _, tag) in parts {
            body.push_str(&format!(
                "<Part><PartNumber>{place}</PartNumber><ETag>{tag}</ETag></Part>"
            ));
        }
        body.push_str("</CompleteMultipartUpload>");
        let answer = self
            .send_within(
                LONG_PATIENCE,
                Method::POST,
                &path,
                query(),
                vec![],
                body.into_bytes(),
            )
            .await?;
        let text = answer.text().await.map_err(|_| Refusal::NoAnswer)?;
        if text.contains("<Error>") {
            return Err(Refusal::Status(500));
        }
        Ok(())
    }

    pub async fn drop_parts(&self, key: &str, upload: &str) -> Result<(), Refusal> {
        let path = self.path(Bucket::Uploads, key);
        let query = vec![("uploadId", upload.to_owned())];
        match self
            .send(Method::DELETE, &path, query, vec![], vec![])
            .await
        {
            Ok(_) | Err(Refusal::Missing) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// For `rushwork storage`. Creates the buckets and their rules. Returns what the storage did not accept.
    pub async fn prepare(&self, studio: &Url) -> Result<Vec<&'static str>, Refusal> {
        let settings = &self.settings;
        for bucket in [&settings.uploads, &settings.private, &settings.media] {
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
        // The worker tidies up after a day. This is for what it could not reach.
        let lifecycle = "<LifecycleConfiguration xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Rule><ID>unfinished</ID><Status>Enabled</Status><Filter><Prefix></Prefix></Filter><Expiration><Days>10</Days></Expiration><AbortIncompleteMultipartUpload><DaysAfterInitiation>2</DaysAfterInitiation></AbortIncompleteMultipartUpload></Rule></LifecycleConfiguration>".to_owned();
        let rules = [
            (&settings.uploads, "cors", cors),
            (&settings.uploads, "lifecycle", lifecycle),
            (&settings.media, "policy", policy.to_string()),
        ];
        let mut refused = Vec::new();
        for (bucket, rule, text) in rules {
            let path = format!("/{bucket}");
            let body = text.into_bytes();
            // Amazon wants a checksum for these.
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
    fn a_name_cannot_leave_the_header_it_stands_in() {
        assert_eq!(
            saved_as("Größe \"1\"\r\nx: y.pdf"),
            "attachment; filename=\"Gr__e _1___x_ y.pdf\"; filename*=UTF-8''Gr%C3%B6%C3%9Fe%20%221%22%0D%0Ax%3A%20y.pdf"
        );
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
