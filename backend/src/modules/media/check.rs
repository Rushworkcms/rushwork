//! The worker looks at an upload. What it holds can still change while it looks, so it only ever decides
//! about bytes that nobody else can write to: those in its own memory, or a copy in the public bucket.

use super::{
    dto::MediaKind,
    images,
    signature::{self, Format},
    store::{Found, Row},
};
use crate::{
    error::Error,
    storage::{Refusal, Storage},
};

/// Pictures are held in memory as a whole.
pub const LARGEST_PICTURE: u64 = 25 * 1024 * 1024;

pub enum Outcome {
    Accepted(Found),
    Refused(&'static str),
}
use Outcome::{Accepted, Refused};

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

pub async fn look(storage: &Storage, row: &Row) -> Result<Outcome, Error> {
    let (from, bucket) = (row.upload(), &storage.settings.uploads);
    let head = match storage.read(bucket, &from, signature::HEAD).await {
        Err(Refusal::Missing) => return Ok(Refused("incomplete")),
        other => other?,
    };
    let bytes = u64::try_from(row.bytes).unwrap_or(0);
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
        let upload = storage.read(bucket, &from, LARGEST_PICTURE).await?.bytes;
        return picture(storage, row, upload).await;
    }

    let format = office(format, &row.name);
    let to = row.file(None, format.extension);
    let download = format.kind == MediaKind::File;
    storage
        .copy(&from, &to, format.content_type, download)
        .await?;
    let media = &storage.settings.media;
    let copy = storage.read(media, &to, signature::HEAD).await?;
    let same = signature::read(&copy.bytes).map(|found| office(found, &row.name)) == Some(format);
    if copy.total != bytes || !same {
        storage.delete(media, &to).await?;
        return Ok(Refused("incomplete"));
    }
    Ok(Accepted(Found {
        kind: format.kind,
        content_type: format.content_type,
        extension: format.extension,
        bytes: row.bytes,
        width: None,
        height: None,
        sizes: Vec::new(),
        copy_bytes: 0,
    }))
}

async fn picture(storage: &Storage, row: &Row, upload: Vec<u8>) -> Result<Outcome, Error> {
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
        let to = row.file(Some(width), format.extension);
        storage.publish(&to, format.content_type, file).await?;
        sizes.push(width);
    }
    let to = row.file(None, format.extension);
    storage
        .publish(&to, format.content_type, picture.bytes)
        .await?;
    Ok(Accepted(Found {
        kind: format.kind,
        content_type: format.content_type,
        extension: format.extension,
        bytes,
        width: Some(side(picture.width)?),
        height: Some(side(picture.height)?),
        sizes,
        copy_bytes,
    }))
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
