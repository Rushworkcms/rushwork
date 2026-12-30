//! A number that keeps every digit. In JSON it is text, because JavaScript would round it.

/// Together with the places after the point, so that it fits into an `i64`.
const MOST_DIGITS: usize = 18;
pub const MOST_PLACES: u8 = 6;

/// The number without its point, such as 1990 for `19.9` with two places.
pub fn parse(text: &str, places: u8) -> Result<i64, &'static str> {
    let text = text.trim();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let numbers = |text: &str| text.bytes().all(|letter| letter.is_ascii_digit());
    if whole.is_empty() || !numbers(whole) || !numbers(part) || digits.ends_with('.') {
        return Err("wrong_kind");
    }
    let part = part.trim_end_matches('0');
    let whole = whole.trim_start_matches('0');
    let places = usize::from(places);
    if part.len() > places {
        return Err("too_many_places");
    }
    if whole.len() + places > MOST_DIGITS {
        return Err("too_many_digits");
    }
    let digits = format!("0{whole}{part:0<places$}");
    digits
        .parse::<i64>()
        .map(|number| sign * number)
        .map_err(|_| "too_many_digits")
}

/// One text for each number, always with all of its places.
pub fn write(number: i64, places: u8) -> String {
    let places = usize::from(places);
    let sign = if number < 0 { "-" } else { "" };
    let digits = format!("{:0>1$}", number.unsigned_abs(), places + 1);
    let (whole, part) = digits.split_at(digits.len() - places);
    if part.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{part}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_stays() {
        for (given, places, number, text) in [
            ("19.9", 2, 1990, "19.90"),
            ("007", 0, 7, "7"),
            ("-0.05", 2, -5, "-0.05"),
            ("-0", 2, 0, "0.00"),
            ("1.500", 1, 15, "1.5"),
            (
                "9007199254740993.01",
                2,
                900_719_925_474_099_301,
                "9007199254740993.01",
            ),
        ] {
            assert_eq!(parse(given, places), Ok(number), "{given}");
            assert_eq!(write(number, places), text);
        }
        for (wrong, places, problem) in [
            ("", 2, "wrong_kind"),
            ("1,5", 2, "wrong_kind"),
            ("1e5", 2, "wrong_kind"),
            ("+1", 2, "wrong_kind"),
            (".5", 2, "wrong_kind"),
            ("5.", 2, "wrong_kind"),
            ("--5", 2, "wrong_kind"),
            ("١", 2, "wrong_kind"),
            ("1.234", 2, "too_many_places"),
            ("12345678901234567", 2, "too_many_digits"),
        ] {
            assert_eq!(parse(wrong, places), Err(problem), "{wrong}");
        }
    }
}
