//! The worker looks at an upload. What it holds can still change while it looks, so it only ever decides
//! about bytes that nobody else can write to: those in its own memory, or a copy in the private bucket.

use sha2::{Digest, Sha256};

use super::{
    archive,
    dto::MediaKind,
    images, probe,
    scan::{NoVerdict, Scan, Verdict},
    service::Desk,
    signature::{self, Format, JPEG},
    store::{Found, POSTER, Row, Stored},
};
use crate::{
    error::Error,
    storage::{Bucket, Refusal, Storage},
};

/// Pictures are held in memory as a whole.
pub const LARGEST_PICTURE: u64 = 25 * 1024 * 1024;

pub enum Outcome {
    Accepted(Box<Found>),
    Refused(&'static str),
    /// The virus scanner does not answer.
    Waits,
}
use Outcome::{Accepted, Refused, Waits};

/// Office files are ZIP files inside, so here the name decides, and only about how the file is called.
fn office(format: Format, name: &str) -> Format {
    if format.extension != "zip" {
        return format;
    }
    let end = name.rsplit('.').next().unwrap_or_default();
    let (content_type, extension) = match end.to_ascii_lowercase().as_str() {
        "docx" => (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "docx",
        ),
        "xlsx" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "xlsx",
        ),
        "pptx" => (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "pptx",
        ),
        "odt" => ("application/vnd.oasis.opendocument.text", "odt"),
        "ods" => ("application/vnd.oasis.opendocument.spreadsheet", "ods"),
        "epub" => ("application/epub+zip", "epub"),
        _ => return format,
    };
    Format {
        content_type,
        extension,
        ..format
    }
}

/// Reads bytes once, for the checksum and for the virus scanner.
struct Reading {
    sum: Sha256,
    scan: Option<Scan>,
}

impl Reading {
    async fn start(scanner: Option<&str>) -> Result<Self, NoVerdict> {
        let scan = match scanner {
            Some(address) => Some(Scan::start(address).await?),
            None => None,
        };
        Ok(Self {
            sum: Sha256::new(),
            scan,
        })
    }

    async fn take(&mut self, bytes: &[u8]) -> Result<(), NoVerdict> {
        self.sum.update(bytes);
        match &mut self.scan {
            Some(scan) => scan.send(bytes).await,
            None => Ok(()),
        }
    }

    /// The checksum, and the verdict if there is a scanner.
    async fn finish(self) -> Result<(String, Option<Verdict>), NoVerdict> {
        let verdict = match self.scan {
            Some(scan) => Some(scan.finish().await?),
            None => None,
        };
        let sum = self.sum.finalize();
        Ok((
            sum.iter().map(|byte| format!("{byte:02x}")).collect(),
            verdict,
        ))
    }
}

const fn problem_of(verdict: Option<&Verdict>) -> Option<&'static str> {
    match verdict {
        Some(Verdict::Infected) => Some("infected"),
        Some(Verdict::NotScannable) => Some("not_scannable"),
        Some(Verdict::Clean) | None => None,
    }
}

/// `None` when the scanner gives no verdict.
async fn read_whole(
    desk: &Desk<'_>,
    bucket: Bucket,
    key: &str,
) -> Result<Option<(String, Option<Verdict>)>, Error> {
    let Ok(mut reading) = Reading::start(desk.scanner).await else {
        return Ok(None);
    };
    let mut answer = desk.storage.open(bucket, key).await?;
    while let Some(chunk) = answer.chunk().await.map_err(|_| Refusal::NoAnswer)? {
        if reading.take(&chunk).await.is_err() {
            return Ok(None);
        }
    }
    Ok(reading.finish().await.ok())
}

/// Looks into a stored file once more. `None` when the scanner gives no verdict.
pub async fn scan_again(desk: &Desk<'_>, stored: &Stored) -> Result<Option<Verdict>, Error> {
    let extension = stored.extension.as_deref().ok_or(Error::Internal)?;
    let key = stored.file(None, extension);
    let read = read_whole(desk, stored.bucket(), &key).await?;
    Ok(read.and_then(|(_, verdict)| verdict))
}

pub async fn look(desk: &Desk<'_>, row: &Row) -> Result<Outcome, Error> {
    let storage = desk.storage;
    let from = row.upload();
    let bytes = u64::try_from(row.bytes).unwrap_or(0);
    if let Some(upload) = &row.upload_id {
        match storage.finish_parts(&from, upload, bytes).await {
            // Something is missing, or an earlier try got this far. The next lines tell which.
            Ok(()) | Err(Refusal::Missing) => {}
            Err(error) => return Err(error.into()),
        }
    }
    let head = match storage.read(Bucket::Uploads, &from, signature::HEAD).await {
        Err(Refusal::Missing) => return Ok(Refused("incomplete")),
        other => other?,
    };
    if head.total != bytes {
        return Ok(Refused("incomplete"));
    }
    let Some(format) = signature::read(&head.bytes) else {
        return Ok(Refused("unknown_kind"));
    };
    if format.kind == MediaKind::Image {
        if bytes > LARGEST_PICTURE {
            return Ok(Refused("picture_too_large"));
        }
        let upload = storage
            .read(Bucket::Uploads, &from, LARGEST_PICTURE)
            .await?
            .bytes;
        return picture(desk, row, upload).await;
    }

    let format = office(format, &row.name);
    let to = row.stored.file(None, format.extension);
    let download = format.kind == MediaKind::File;
    storage
        .copy(
            (Bucket::Uploads, &from),
            (Bucket::Private, &to),
            format.content_type,
            download,
        )
        .await?;
    // From here on it is about the copy.
    let outcome = copied(desk, row, format, &to, bytes).await;
    if !matches!(outcome, Ok(Accepted(_))) {
        storage.delete(Bucket::Private, &to).await?;
    }
    outcome
}

async fn copied(
    desk: &Desk<'_>,
    row: &Row,
    format: Format,
    key: &str,
    bytes: u64,
) -> Result<Outcome, Error> {
    let storage = desk.storage;
    let copy = storage.read(Bucket::Private, key, signature::HEAD).await?;
    let same = signature::read(&copy.bytes).map(|found| office(found, &row.name)) == Some(format);
    if copy.total != bytes || !same {
        return Ok(Refused("incomplete"));
    }
    if copy.bytes.starts_with(b"PK")
        && let Err(problem) = look_inside(storage, key, bytes, format.extension).await?
    {
        return Ok(Refused(problem));
    }
    let Some((sha256, verdict)) = read_whole(desk, Bucket::Private, key).await? else {
        return Ok(Waits);
    };
    if let Some(problem) = problem_of(verdict.as_ref()) {
        return Ok(Refused(problem));
    }
    let mut found = Found {
        kind: format.kind,
        content_type: format.content_type,
        extension: format.extension,
        bytes: row.bytes,
        width: None,
        height: None,
        sizes: Vec::new(),
        copy_bytes: 0,
        seconds: None,
        poster: false,
        sha256,
        scanned: verdict.is_some(),
    };
    if matches!(format.kind, MediaKind::Video | MediaKind::Audio) {
        describe(desk, row, key, &mut found).await?;
    }
    Ok(Accepted(Box::new(found)))
}

async fn look_inside(
    storage: &Storage,
    key: &str,
    bytes: u64,
    extension: &str,
) -> Result<Result<(), &'static str>, Error> {
    let from = bytes.saturating_sub(archive::END);
    let end = storage
        .part(Bucket::Private, key, from, archive::END)
        .await?;
    let list = match archive::find(&end.bytes, bytes) {
        Ok(list) => list,
        Err(problem) => return Ok(Err(problem)),
    };
    if list.bytes == 0 {
        return Ok(Err("broken_archive"));
    }
    let names = storage
        .part(Bucket::Private, key, list.from, list.bytes)
        .await?;
    Ok(archive::check(&names.bytes, list, extension))
}

/// The length of a video or a sound, and a still picture. Without them the file is as good as before.
async fn describe(desk: &Desk<'_>, row: &Row, key: &str, found: &mut Found) -> Result<(), Error> {
    let Some(url) = desk.probe else {
        return Ok(());
    };
    let file = desk.storage.open(Bucket::Private, key).await?;
    let Some(facts) = probe::ask(url, file, found.bytes).await else {
        return Ok(());
    };
    found.seconds = facts.seconds;
    if found.kind != MediaKind::Video {
        return Ok(());
    }
    (found.width, found.height) = (facts.width, facts.height);
    let Some(still) = facts.still else {
        return Ok(());
    };
    // The still comes from a program that read an unknown file, so it is written again like every picture.
    let again = tokio::task::spawn_blocking(move || images::write_again(JPEG, &still)).await;
    let Ok(Ok(picture)) = again else {
        return Ok(());
    };
    found.copy_bytes = i64::try_from(picture.bytes.len()).map_err(|_| Error::Internal)?;
    found.poster = true;
    let to = row.stored.poster_file();
    Ok(desk
        .storage
        .save(Bucket::Private, &to, POSTER.1, picture.bytes)
        .await?)
}

async fn picture(desk: &Desk<'_>, row: &Row, upload: Vec<u8>) -> Result<Outcome, Error> {
    let storage = desk.storage;
    let Ok(mut reading) = Reading::start(desk.scanner).await else {
        return Ok(Waits);
    };
    if reading.take(&upload).await.is_err() {
        return Ok(Waits);
    }
    let Ok((sha256, verdict)) = reading.finish().await else {
        return Ok(Waits);
    };
    if let Some(problem) = problem_of(verdict.as_ref()) {
        return Ok(Refused(problem));
    }
    let work = move || {
        let format = signature::read(&upload).filter(|format| format.kind == MediaKind::Image);
        images::write_again(format.ok_or("broken_picture")?, &upload)
    };
    // A decoder that gives up in an unexpected way takes only this picture with it.
    let picture = match tokio::task::spawn_blocking(work).await {
        Ok(Ok(picture)) => picture,
        Ok(Err(problem)) => return Ok(Refused(problem)),
        Err(_) => return Ok(Refused("broken_picture")),
    };
    let format = picture.format;
    let whole = |number: usize| i64::try_from(number).map_err(|_| Error::Internal);
    let side = |number: u32| i32::try_from(number).map_err(|_| Error::Internal);
    let bytes = whole(picture.bytes.len())?;
    let (mut sizes, mut copy_bytes) = (Vec::new(), 0);
    for (width, file) in picture.sizes {
        let width = side(width)?;
        copy_bytes += whole(file.len())?;
        let to = row.stored.file(Some(width), format.extension);
        storage
            .save(Bucket::Private, &to, format.content_type, file)
            .await?;
        sizes.push(width);
    }
    let to = row.stored.file(None, format.extension);
    storage
        .save(Bucket::Private, &to, format.content_type, picture.bytes)
        .await?;
    Ok(Accepted(Box::new(Found {
        kind: format.kind,
        content_type: format.content_type,
        extension: format.extension,
        bytes,
        width: Some(side(picture.width)?),
        height: Some(side(picture.height)?),
        sizes,
        copy_bytes,
        seconds: None,
        poster: false,
        sha256,
        scanned: verdict.is_some(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_only_decides_between_kinds_of_zip() {
        let zip = signature::read(b"PK\x03\x04").unwrap();
        assert_eq!(office(zip, "Prices.XLSX").extension, "xlsx");
        assert_eq!(office(zip, "page.html").extension, "zip");
        let pdf = signature::read(b"%PDF-1.4").unwrap();
        assert_eq!(office(pdf, "Prices.xlsx"), pdf);
    }
}
