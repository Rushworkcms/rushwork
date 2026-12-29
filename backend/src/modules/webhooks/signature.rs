//! https://www.standardwebhooks.com. The secret is made again for every message, so no database holds it.

use base64::{Engine, engine::general_purpose::STANDARD};
use zeroize::Zeroizing;

use crate::{
    config::Key,
    keyed,
    modules::projects::ids::{ProjectId, WebhookId},
};

pub struct Secret(Zeroizing<[u8; 32]>);

impl Secret {
    /// The IDs are part of it, so a salt that was copied to another row signs nothing for this one.
    pub fn of(key: &Key, project: ProjectId, webhook: WebhookId, salt: &[u8]) -> Self {
        let value = [project.0.as_bytes(), webhook.0.as_bytes(), salt].concat();
        Self(Zeroizing::new(keyed::hash(key, "webhook", &value)))
    }

    /// What the other side stores.
    pub fn text(&self) -> String {
        format!("whsec_{}", STANDARD.encode(*self.0))
    }

    pub fn sign(&self, id: &str, timestamp: i64, body: &str) -> String {
        let signed = format!("{id}.{timestamp}.{body}");
        let hash = keyed::plain(&self.0, signed.as_bytes());
        format!("v1,{}", STANDARD.encode(hash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from the description of Standard Webhooks.
    #[test]
    fn signs_like_the_published_example() {
        let key = STANDARD.decode("MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw").unwrap();
        let key: [u8; 24] = key.try_into().unwrap();
        let signed = "msg_p5jXN8AQM9LWM0D4loKWxJek.1614265330.{\"test\": 2432232314}";
        assert_eq!(
            STANDARD.encode(keyed::plain(&key, signed.as_bytes())),
            "g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE="
        );
    }
}
