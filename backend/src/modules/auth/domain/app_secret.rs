//! The secret that an authenticator app and this server share (RFC 6238: SHA-1, 6 digits, 30 seconds,
//! because many apps silently ignore any other choice).

use qrcodegen::{QrCode, QrCodeEcc};
use totp_rs::{Builder, Secret, Totp};
use zeroize::Zeroizing;

use super::token::fill_random;
use crate::error::Error;

const LENGTH: usize = 20;

/// 160 random bits. It has no `Debug` and no `==`, so it cannot be printed or compared by accident.
pub struct AppSecret(Zeroizing<[u8; LENGTH]>);

/// Squares as one SVG path, in a drawing that is `size` wide and high.
pub struct Picture {
    pub size: i32,
    pub path: String,
}

impl AppSecret {
    pub fn random() -> Result<Self, Error> {
        let mut bytes = Zeroizing::new([0; LENGTH]);
        fill_random(&mut *bytes)?;
        Ok(Self(bytes))
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        Some(Self(Zeroizing::new(bytes.try_into().ok()?)))
    }

    pub fn bytes(&self) -> &[u8] {
        self.0.as_slice()
    }

    fn builder(&self) -> Builder {
        // One step early or late, for clocks that differ a little.
        Builder::new()
            .with_secret(Secret::new_stack(*self.0))
            .with_skew(1)
    }

    fn totp(&self) -> Result<Totp, Error> {
        self.builder().build().map_err(|_| Error::Internal)
    }

    /// The 30-second step this code belongs to. The caller must use that step up, so the code works once.
    pub fn step_of(&self, typed: &str, now: u64) -> Result<Option<i64>, Error> {
        let digits: Zeroizing<String> =
            Zeroizing::new(typed.chars().filter(|letter| *letter != ' ').collect());
        let step = self.totp()?.check(&digits, now);
        step.map(|step| i64::try_from(step).map_err(|_| Error::Internal))
            .transpose()
    }

    /// For typing by hand, in groups of four.
    pub fn key(&self) -> String {
        let text = Zeroizing::new(Secret::new_stack(*self.0).to_base32());
        let mut key = String::with_capacity(text.len() * 2);
        for (index, letter) in text.chars().enumerate() {
            if index > 0 && index % 4 == 0 {
                key.push(' ');
            }
            key.push(letter);
        }
        key
    }

    pub fn picture(&self, site: &str, account: &str) -> Result<Picture, Error> {
        // A colon separates the two names in the address, so neither may hold one.
        let address = self
            .builder()
            .with_issuer(Some(site.replace(':', " ")))
            .with_account_name(account.replace(':', " "))
            .build()
            .and_then(|totp| totp.to_url())
            .map(Zeroizing::new)
            .map_err(|_| Error::Internal)?;
        let code = QrCode::encode_text(&address, QrCodeEcc::Medium).map_err(|_| Error::Internal)?;
        let mut path = String::new();
        for y in 0..code.size() {
            for x in (0..code.size()).filter(|x| code.get_module(*x, y)) {
                path.push_str(&format!("M{x} {y}h1v1h-1z"));
            }
        }
        Ok(Picture {
            size: code.size(),
            path,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test values of RFC 6238, cut to 6 digits.
    #[test]
    fn follows_the_standard() {
        let secret = AppSecret::from_bytes(b"12345678901234567890").unwrap();
        for (time, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (20_000_000_000, "353130"),
        ] {
            let step = i64::try_from(time / 30).unwrap();
            assert_eq!(secret.step_of(code, time).unwrap(), Some(step));
        }
    }

    #[test]
    fn accepts_one_step_early_or_late_and_only_six_digits() {
        let secret = AppSecret::from_bytes(b"12345678901234567890").unwrap();
        let at = |time, code: &str| secret.step_of(code, time).unwrap();
        assert_eq!(at(59, "287 082"), Some(1));
        assert_eq!(at(89, "287082"), Some(1));
        assert_eq!(at(29, "287082"), Some(1));
        assert_eq!(at(90, "287082"), None);
        for wrong in ["", "28708", "2870820", "+87082", "28708a", "٢٨٧٠٨٢"] {
            assert_eq!(at(59, wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_key_and_the_picture_hold_the_same_secret() {
        let secret = AppSecret::from_bytes(b"12345678901234567890").unwrap();
        assert_eq!(secret.key(), "GEZD GNBV GY3T QOJQ GEZD GNBV GY3T QOJQ");
        let picture = secret.picture("North: news", "you@example.com").unwrap();
        assert!(picture.size >= 21 && picture.path.starts_with("M0 0h1v1h-1z"));
    }
}
