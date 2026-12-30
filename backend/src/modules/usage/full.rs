use std::fmt;

use crate::config::GB;

/// A limit that leaves no room for one thing more: what is there, and the limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Full {
    Websites(i64, i32),
    Keys(i64, i32),
    /// In bytes.
    Storage(i64, i64),
}

/// "1.2 GB", as the Studio writes it.
fn size(bytes: i64) -> String {
    let (unit, name) = if bytes >= GB {
        (GB, "GB")
    } else {
        (GB / 1024, "MB")
    };
    let tenths = (bytes.saturating_mul(10) + unit / 2) / unit;
    match (tenths / 10, tenths % 10) {
        (whole, 0) => format!("{whole} {name}"),
        (whole, tenth) => format!("{whole}.{tenth} {name}"),
    }
}

impl fmt::Display for Full {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Websites(used, most) => write!(
                text,
                "This project has {used} of {most} websites, so this one was not added. All others keep working. Remove one first"
            ),
            Self::Keys(used, most) => write!(
                text,
                "This project has {used} of {most} working API keys, so this one was not created. All others keep working. Revoke one first"
            ),
            Self::Storage(used, most) => write!(
                text,
                "This project uses {} of {}, so this file does not fit. All others stay. Delete some first",
                size(used),
                size(most)
            ),
        }?;
        text.write_str(", or ask the person who runs this server for more.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_short_and_never_empty() {
        for (bytes, text) in [
            (0, "0 MB"),
            (GB / 1024 * 5 / 2, "2.5 MB"),
            (GB, "1 GB"),
            (GB * 6 / 5, "1.2 GB"),
            (GB * 10, "10 GB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }
}
