use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, header, request::Parts},
};
use ipnet::IpNet;
use uuid::Uuid;

use super::RequestId;
use crate::{App, error::Error};

/// Who sent this request, for limits, the audit log and the device list.
#[derive(Clone, Debug)]
pub struct Client {
    pub address: IpAddr,
    /// Only fixed words, such as "Firefox on Linux". Never what the browser sent.
    pub device: String,
    pub request_id: Uuid,
}

impl Client {
    /// For a command that somebody runs on the server itself.
    pub fn on_the_server() -> Self {
        Self {
            address: Ipv4Addr::LOCALHOST.into(),
            device: "Command on the server".into(),
            request_id: Uuid::now_v7(),
        }
    }

    /// For what somebody planned and the worker does at its time.
    pub fn at_its_time() -> Self {
        Self {
            device: "Planned work".into(),
            ..Self::on_the_server()
        }
    }

    /// One home or company often holds a whole /64 of IPv6, so all of it shares one limit.
    pub fn network(&self) -> IpAddr {
        match self.address {
            IpAddr::V4(_) => self.address,
            IpAddr::V6(address) => IpAddr::V6((address.to_bits() & !u128::from(u64::MAX)).into()),
        }
    }
}

impl FromRequestParts<App> for Client {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let ConnectInfo(peer) = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .ok_or(Error::Internal)?;
        let RequestId(request_id) = parts.extensions.get::<RequestId>().ok_or(Error::Internal)?;
        let agent = parts
            .headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok());
        Ok(Self {
            address: address(peer.ip(), &parts.headers, &app.settings.trusted_proxies),
            device: device(agent.unwrap_or_default()),
            request_id: *request_id,
        })
    }
}

/// Reads `X-Forwarded-For` from the right, and stops at the first address that is not one of our proxies.
/// Everything left of it was written by the client and can be a lie.
fn address(peer: IpAddr, headers: &HeaderMap, trusted: &[IpNet]) -> IpAddr {
    let ours = |address: &IpAddr| trusted.iter().any(|network| network.contains(address));
    let mut client = peer.to_canonical();
    let hops = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|hop| hop.trim().parse::<IpAddr>())
        .collect::<Vec<_>>();
    for hop in hops.into_iter().rev() {
        let (true, Ok(hop)) = (ours(&client), hop) else {
            break;
        };
        client = hop.to_canonical();
    }
    client
}

fn device(agent: &str) -> String {
    let find = |names: &[(&str, &'static str)]| {
        names
            .iter()
            .find(|(mark, _)| agent.contains(mark))
            .map(|(_, name)| *name)
    };
    // Order matters: Edge and Opera also say Chrome, and Chrome also says Safari.
    let browser = find(&[
        ("Edg", "Edge"),
        ("OPR/", "Opera"),
        ("Firefox/", "Firefox"),
        ("FxiOS/", "Firefox"),
        ("CriOS/", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]);
    let system = find(&[
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Windows", "Windows"),
        ("Mac OS X", "Mac"),
        ("CrOS", "ChromeOS"),
        ("Linux", "Linux"),
    ]);
    match (browser, system) {
        (Some(browser), Some(system)) => format!("{browser} on {system}"),
        (Some(name), None) | (None, Some(name)) => name.to_owned(),
        (None, None) => "Unknown device".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(peer: &str, forwarded: &str, trusted: &[&str]) -> String {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", forwarded.parse().unwrap());
        let trusted: Vec<IpNet> = trusted.iter().map(|text| text.parse().unwrap()).collect();
        address(peer.parse().unwrap(), &headers, &trusted).to_string()
    }

    #[test]
    fn only_our_proxies_may_name_the_client() {
        assert_eq!(seen("203.0.113.7", "1.1.1.1", &[]), "203.0.113.7");
        assert_eq!(
            seen("203.0.113.7", "1.1.1.1", &["10.0.0.0/8"]),
            "203.0.113.7"
        );
        assert_eq!(
            seen("10.0.0.2", "1.1.1.1, 203.0.113.7", &["10.0.0.0/8"]),
            "203.0.113.7"
        );
        assert_eq!(
            seen(
                "10.0.0.2",
                "1.1.1.1, 203.0.113.7, 10.0.0.3",
                &["10.0.0.0/8"]
            ),
            "203.0.113.7"
        );
        assert_eq!(
            seen("10.0.0.2", "203.0.113.7, nonsense", &["10.0.0.0/8"]),
            "10.0.0.2"
        );
        assert_eq!(
            seen("::ffff:10.0.0.2", "203.0.113.7", &["10.0.0.0/8"]),
            "203.0.113.7"
        );
    }

    #[test]
    fn devices_have_plain_names() {
        for (agent, name) in [
            (
                "Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0",
                "Firefox on Linux",
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0",
                "Edge on Windows",
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1",
                "Safari on iPhone",
            ),
            (
                "Mozilla/5.0 (Linux; Android 16) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36",
                "Chrome on Android",
            ),
            ("<script>alert(1)</script>", "Unknown device"),
            ("", "Unknown device"),
        ] {
            assert_eq!(device(agent), name);
        }
    }
}
