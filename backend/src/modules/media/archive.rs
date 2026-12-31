//! Looks at the list of files in a ZIP, which office files are too. Nothing is ever unpacked here.
//! The format: https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT

/// The end of the list stands in the last bytes, behind a comment of at most 64 KB.
pub const END: u64 = 22 + 65_535;
pub const LARGEST_LIST: u64 = 16 * 1024 * 1024;
const MOST_FILES: usize = 10_000;
/// Unpacked, all files together.
const MOST_UNPACKED: u64 = 10 * 1024 * 1024 * 1024;
/// A normal archive becomes a few times smaller. A bomb becomes a thousand times smaller.
const MOST_RATIO: u64 = 200;
const SMALL: u64 = 100 * 1024 * 1024;

type Problem = &'static str;
const BROKEN: Problem = "broken_archive";
const UNSAFE: Problem = "unsafe_archive";
const TOO_LARGE: Problem = "archive_too_large";
const MACROS: Problem = "has_macros";
const NOT_OFFICE: Problem = "not_an_office_file";

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    let part = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(part.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    let part = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(part.try_into().ok()?))
}

/// Where the list of files stands: its first byte and its length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List {
    pub from: u64,
    pub bytes: u64,
    files: u16,
}

/// Reads the last bytes of a file that is `total` bytes long.
pub fn find(end: &[u8], total: u64) -> Result<List, Problem> {
    let places = 0..end.len().saturating_sub(21);
    let mark = |at: &usize| end.get(*at..*at + 4) == Some(b"PK\x05\x06");
    // The comment behind the mark has to end with the file, so a mark inside a comment does not count.
    let fits =
        |at: &usize| short(end, at + 20).is_some_and(|len| at + 22 + usize::from(len) == end.len());
    let at = places.rev().find(|at| mark(at) && fits(at)).ok_or(BROKEN)?;
    let (Some(files), Some(bytes), Some(from)) =
        (short(end, at + 10), long(end, at + 12), long(end, at + 16))
    else {
        return Err(BROKEN);
    };
    // These values say that the real ones stand somewhere else, which only archives over 4 GB need.
    if files == u16::MAX || bytes == u32::MAX || from == u32::MAX {
        return Err(TOO_LARGE);
    }
    let list = List {
        from: from.into(),
        bytes: bytes.into(),
        files,
    };
    if list.bytes > LARGEST_LIST || usize::from(files) > MOST_FILES {
        return Err(TOO_LARGE);
    }
    let own = u64::try_from(end.len() - at).map_err(|_| BROKEN)?;
    // Something between the list and its end, or in front of the archive, is read differently by different programs.
    if list.from + list.bytes + own != total {
        return Err(BROKEN);
    }
    Ok(list)
}

fn is_unsafe(name: &str) -> bool {
    name.starts_with('/')
        || name.contains(['\\', ':', '\0'])
        || name.chars().any(char::is_control)
        || name.split('/').any(|part| part == "..")
}

/// `extension` is what the file will be called. Office files must hold what their programs look for.
pub fn check(bytes: &[u8], list: List, extension: &str) -> Result<(), Problem> {
    let (mut at, mut names) = (0, Vec::new());
    let (mut packed, mut unpacked) = (0u64, 0u64);
    while at < bytes.len() {
        if bytes.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(BROKEN);
        }
        let size = |from| long(bytes, at + from).ok_or(BROKEN);
        let length = |from| short(bytes, at + from).map(usize::from).ok_or(BROKEN);
        packed += u64::from(size(20)?);
        unpacked += u64::from(size(24)?);
        let (name, extra, comment) = (length(28)?, length(30)?, length(32)?);
        // The upper half holds the kind of file on Linux and macOS.
        if (size(38)? >> 16) & 0o170_000 == 0o120_000 {
            return Err(UNSAFE);
        }
        let start = at + 46;
        let name = bytes.get(start..start + name).ok_or(BROKEN)?;
        // Older programs wrote names in other alphabets. What matters here is the same in all of them.
        names.push(String::from_utf8_lossy(name).to_ascii_lowercase());
        at = start + name.len() + extra + comment;
    }
    if at != bytes.len() || names.len() != usize::from(list.files) {
        return Err(BROKEN);
    }
    if names.iter().any(|name| is_unsafe(name)) {
        return Err(UNSAFE);
    }
    // Files that lie on top of each other are packed into fewer bytes than they claim.
    let bomb = unpacked > SMALL && unpacked / packed.max(1) > MOST_RATIO;
    if packed > list.from || unpacked > MOST_UNPACKED || bomb {
        return Err(TOO_LARGE);
    }
    let has = |name: &str| names.iter().any(|found| found == name);
    let under = |start: &str| names.iter().any(|found| found.starts_with(start));
    if names.iter().any(|name| name.ends_with("vbaproject.bin"))
        || (matches!(extension, "odt" | "ods") && (under("basic/") || under("scripts/")))
    {
        return Err(MACROS);
    }
    let right = match extension {
        "docx" => has("[content_types].xml") && under("word/"),
        "xlsx" => has("[content_types].xml") && under("xl/"),
        "pptx" => has("[content_types].xml") && under("ppt/"),
        "odt" | "ods" => has("mimetype") && has("content.xml"),
        "epub" => has("mimetype") && has("meta-inf/container.xml"),
        _ => true,
    };
    right.then_some(()).ok_or(NOT_OFFICE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An archive of empty files, with the sizes and the kind that each one claims.
    fn zip(files: &[(&str, u32, u32, u32)], comment: &[u8]) -> Vec<u8> {
        let mut bytes = b"PK\x03\x04".to_vec();
        bytes.resize(1000, 0);
        let from = bytes.len() as u32;
        for (name, packed, unpacked, kind) in files {
            let mut one = b"PK\x01\x02".to_vec();
            one.resize(46, 0);
            one[20..24].copy_from_slice(&packed.to_le_bytes());
            one[24..28].copy_from_slice(&unpacked.to_le_bytes());
            one[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            one[38..42].copy_from_slice(&(kind << 16).to_le_bytes());
            one.extend_from_slice(name.as_bytes());
            bytes.extend(one);
        }
        let list = bytes.len() as u32 - from;
        bytes.extend_from_slice(b"PK\x05\x06\0\0\0\0\0\0");
        bytes.extend((files.len() as u16).to_le_bytes());
        bytes.extend(list.to_le_bytes());
        bytes.extend(from.to_le_bytes());
        bytes.extend((comment.len() as u16).to_le_bytes());
        bytes.extend_from_slice(comment);
        bytes
    }

    fn look(bytes: &[u8], extension: &str) -> Result<(), Problem> {
        let end = &bytes[bytes.len().saturating_sub(END as usize)..];
        let list = find(end, bytes.len() as u64)?;
        let from = list.from as usize;
        check(&bytes[from..from + list.bytes as usize], list, extension)
    }

    const FILE: u32 = 0o100_644;

    #[test]
    fn a_normal_archive_and_a_real_office_file_pass() {
        let plain = zip(
            &[("a/b.txt", 10, 20, FILE), ("ä.txt", 0, 0, 0)],
            b"PK\x05\x06",
        );
        assert_eq!(look(&plain, "zip"), Ok(()));
        let office = [
            ("[Content_Types].xml", 1, 1, 0),
            ("word/document.xml", 1, 1, 0),
        ];
        assert_eq!(look(&zip(&office, b""), "docx"), Ok(()));
        assert_eq!(look(&zip(&office, b""), "xlsx"), Err(NOT_OFFICE));
    }

    #[test]
    fn what_could_harm_is_refused() {
        for name in ["../x", "a/../../x", "/etc/x", "c:\\x", "a\\..\\x", "a\nb"] {
            assert_eq!(
                look(&zip(&[(name, 1, 1, 0)], b""), "zip"),
                Err(UNSAFE),
                "{name}"
            );
        }
        let link = zip(&[("link", 1, 1, 0o120_777)], b"");
        assert_eq!(look(&link, "zip"), Err(UNSAFE));
        let macros = [
            ("[Content_Types].xml", 1, 1, 0),
            ("xl/workbook.xml", 1, 1, 0),
            ("xl/vbaProject.bin", 1, 1, 0),
        ];
        assert_eq!(look(&zip(&macros, b""), "xlsx"), Err(MACROS));
        assert_eq!(look(&zip(&macros, b""), "zip"), Err(MACROS));
        let bomb = zip(&[("zeros", 900, 4_000_000_000, 0)], b"");
        assert_eq!(look(&bomb, "zip"), Err(TOO_LARGE));
        let on_top_of_each_other = zip(&[("a", 900, 900, 0), ("b", 900, 900, 0)], b"");
        assert_eq!(look(&on_top_of_each_other, "zip"), Err(TOO_LARGE));
    }

    #[test]
    fn a_broken_one_is_refused() {
        let good = zip(&[("a", 1, 1, 0)], b"");
        assert_eq!(look(&good[..good.len() - 1], "zip"), Err(BROKEN));
        assert_eq!(look(b"PK\x03\x04", "zip"), Err(BROKEN));
        let mut in_front = b"MZ".to_vec();
        in_front.extend(&good);
        assert_eq!(look(&in_front, "zip"), Err(BROKEN));
        let mut fewer = good;
        let count = fewer.len() - 12;
        fewer[count] = 9;
        assert_eq!(look(&fewer, "zip"), Err(BROKEN));
    }
}
