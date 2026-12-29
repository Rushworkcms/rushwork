//! Asks whether a password appears in a known leak. Only the first 5 characters of its SHA-1 hash leave the server,
//! and hundreds of other passwords share them.

use std::time::Duration;

use sha1::{Digest, Sha1};
use url::Url;

pub struct LeakCheck(Option<(reqwest::Client, Url)>);

impl LeakCheck {
    pub fn new(address: Option<Url>) -> anyhow::Result<Self> {
        let Some(address) = address else {
            return Ok(Self(None));
        };
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("Rushwork")
            .build()?;
        Ok(Self(Some((client, address))))
    }

    /// When the service does not answer, the password is accepted: the built-in rules still applied.
    pub async fn is_leaked(&self, password: &str) -> bool {
        let Some((client, address)) = &self.0 else {
            return false;
        };
        let hash: String = Sha1::digest(password)
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        let Some((start, rest)) = hash.split_at_checked(5) else {
            return false;
        };
        let answer = async {
            let url = address.join(start).ok()?;
            // Padding hides from the network how many matches there were.
            let answer = client
                .get(url)
                .header("Add-Padding", "true")
                .send()
                .await
                .ok()?;
            answer.error_for_status().ok()?.text().await.ok()
        };
        let Some(list) = answer.await else {
            tracing::warn!("The leak check did not answer. Only the built-in rules were used");
            return false;
        };
        list.lines()
            .filter_map(|line| line.trim().split_once(':'))
            .any(|(ending, times)| ending.eq_ignore_ascii_case(rest) && times != "0")
    }
}
