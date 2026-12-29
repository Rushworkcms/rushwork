//! One form for every hostname, so two spellings of one name can never count as two.

use idna::uts46::{AsciiDenyList, DnsLength, Hyphens, Uts46};
use url::Url;

/// The record name in front of the host must still fit into the 253 characters of DNS.
const LONGEST: usize = 253 - "_rushwork-challenge.".len();

pub fn parse(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("required");
    }
    if text.contains("://") || text.contains(['/', ':', '?', '#', '@']) {
        return Err("full_address");
    }
    if text.contains('*') {
        return Err("wildcard");
    }
    let text = text.strip_suffix('.').unwrap_or(text);
    let host = Uts46::new()
        .to_ascii(
            text.as_bytes(),
            AsciiDenyList::URL,
            Hyphens::CheckFirstLast,
            DnsLength::Verify,
        )
        .map_err(|_| "invalid_host")?;
    let plain = host
        .bytes()
        .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.'));
    if !plain {
        return Err("invalid_host");
    }
    let (_, last) = host.rsplit_once('.').ok_or("single_word")?;
    // Browsers read a name whose last part is a number as an IP address, also in disguise.
    let number = last.bytes().all(|byte| byte.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if number {
        return Err("ip_address");
    }
    if host.len() > LONGEST {
        return Err("too_long");
    }
    Ok(host.into_owned())
}

/// How visitors see a name with letters outside a to z. `None` when it looks the same.
pub fn readable(host: &str) -> Option<String> {
    let (text, result) =
        Uts46::new().to_unicode(host.as_bytes(), AsciiDenyList::URL, Hyphens::Allow);
    (result.is_ok() && text != host).then(|| text.into_owned())
}

/// `http://localhost` with any port.
pub fn is_localhost(origin: &str) -> bool {
    Url::parse(origin).is_ok_and(|url| {
        url.scheme() == "http"
            && url.host_str() == Some("localhost")
            && url.origin().ascii_serialization() == origin
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_form_for_one_name() {
        for (typed, stored) in [
            (" WWW.Example.COM ", "www.example.com"),
            ("www.example.com.", "www.example.com"),
            ("bücher.example", "xn--bcher-kva.example"),
            ("xn--bcher-kva.example", "xn--bcher-kva.example"),
            // The first letter is Cyrillic, so it is another name and shows as one.
            ("аpple.example", "xn--pple-43d.example"),
        ] {
            assert_eq!(parse(typed).as_deref(), Ok(stored), "{typed}");
        }
        assert_eq!(
            readable("xn--bcher-kva.example").as_deref(),
            Some("bücher.example")
        );
        assert_eq!(readable("www.example.com"), None);
    }

    #[test]
    fn everything_that_is_no_hostname_is_refused() {
        for (typed, problem) in [
            ("", "required"),
            ("https://www.example.com/blog", "full_address"),
            ("www.example.com/blog", "full_address"),
            ("www.example.com:8080", "full_address"),
            ("you@example.com", "full_address"),
            ("*.example.com", "wildcard"),
            ("localhost", "single_word"),
            ("127.0.0.1", "ip_address"),
            ("127.1", "ip_address"),
            ("0x7f.1", "ip_address"),
            ("1.0x7f", "ip_address"),
            ("①.②.③.④", "ip_address"),
            ("[::1]", "full_address"),
            ("a b.example", "invalid_host"),
            ("a_b.example", "invalid_host"),
            ("-a.example", "invalid_host"),
            ("a..example", "invalid_host"),
            ("a%2e.example", "invalid_host"),
        ] {
            assert_eq!(parse(typed), Err(problem), "{typed}");
        }
        let long = format!("{}example", "abcdefghi.".repeat(23));
        assert_eq!(parse(&long), Err("too_long"));
    }

    #[test]
    fn only_plain_localhost_is_localhost() {
        for good in ["http://localhost", "http://localhost:3000"] {
            assert!(is_localhost(good), "{good}");
        }
        for wrong in [
            "null",
            "https://localhost",
            "http://localhost.example.com",
            "http://localhost:3000/",
            "http://LOCALHOST",
            "http://127.0.0.1",
            "http://localhost@evil.example",
        ] {
            assert!(!is_localhost(wrong), "{wrong}");
        }
    }
}
