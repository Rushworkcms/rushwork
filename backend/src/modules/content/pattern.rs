//! Regular expressions that people write for a field. The engine needs time in line with the length of the text,
//! whatever the pattern is, and the limits keep the pattern itself small (ASVS 1.3.12).

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

const LONGEST: usize = 200;
const LARGEST: usize = 256 * 1024;
const DEEPEST: u32 = 10;
/// Reading a pattern costs more than using it, and a release uses each one for thousands of entries.
const KEPT: usize = 200;

static KNOWN: LazyLock<Mutex<HashMap<String, Regex>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    /// A regular expression in the syntax of the Rust crate `regex`. The whole value has to match.
    #[schema(example = "[A-Z]{2}-[0-9]{4}")]
    pub matches: String,
    /// What editors read when a value does not match.
    #[schema(example = "Two capital letters, a hyphen and four digits, such as LA-0042.")]
    pub help: String,
}

fn build(text: &str) -> Result<Regex, &'static str> {
    if text.is_empty() || text.chars().count() > LONGEST {
        return Err("invalid_pattern");
    }
    let read = |text: &str| {
        RegexBuilder::new(text)
            .size_limit(LARGEST)
            .dfa_size_limit(LARGEST)
            .nest_limit(DEEPEST)
            .build()
            .map_err(|error| match error {
                regex::Error::CompiledTooBig(_) => "pattern_too_large",
                _ => "invalid_pattern",
            })
    };
    // Alone first: `a)|(b` is no pattern, but would be one between the two brackets.
    read(text)?;
    read(&format!(r"\A(?:{text})\z"))
}

impl Pattern {
    pub fn check(&self) -> Result<(), &'static str> {
        build(&self.matches)?;
        let help = super::handlers::sentence(&self.help).map_err(|_| "invalid_pattern_help")?;
        (!help.is_empty())
            .then_some(())
            .ok_or("invalid_pattern_help")
    }

    /// A pattern that no longer reads matches nothing.
    pub fn fits(&self, value: &str) -> bool {
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pattern) = known.get(&self.matches) {
            let pattern = pattern.clone();
            drop(known);
            return pattern.is_match(value);
        }
        let Ok(pattern) = build(&self.matches) else {
            return false;
        };
        if known.len() >= KEPT {
            known.clear();
        }
        known.insert(self.matches.clone(), pattern.clone());
        drop(known);
        pattern.is_match(value)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn pattern(matches: &str) -> Pattern {
        Pattern {
            matches: matches.to_owned(),
            help: "Help".to_owned(),
        }
    }

    #[test]
    fn the_whole_value_has_to_match() {
        let number = pattern("[A-Z]{2}-[0-9]{4}");
        assert!(number.check().is_ok());
        assert!(number.fits("LA-0042"));
        for wrong in ["LA-00421", "xLA-0042", "LA-0042\n", ""] {
            assert!(!number.fits(wrong), "{wrong:?}");
        }
        let either = pattern("a|b");
        assert!(either.fits("b") && !either.fits("bc") && !either.fits("ca"));
        assert!(!pattern("(?m)^a$").fits("x\na"));
    }

    #[test]
    fn a_costly_pattern_is_refused() {
        let deep = format!("{}a{}", "(".repeat(11), ")".repeat(11));
        for (wrong, problem) in [
            ("", "invalid_pattern"),
            ("(", "invalid_pattern"),
            ("a)|(b", "invalid_pattern"),
            (r"(a)\1", "invalid_pattern"),
            ("(?=a)", "invalid_pattern"),
            (&"a".repeat(201), "invalid_pattern"),
            (&deep, "invalid_pattern"),
            (r"\w{500}{50}", "pattern_too_large"),
        ] {
            assert_eq!(pattern(wrong).check(), Err(problem), "{wrong}");
        }
        assert!(
            Pattern {
                help: " ".to_owned(),
                ..pattern("a")
            }
            .check()
            .is_err()
        );
        // Endless in an engine that tries every way.
        let slow = pattern("(a+)+b");
        assert!(slow.check().is_ok());
        let started = Instant::now();
        assert!(!slow.fits(&"a".repeat(50_000)));
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
