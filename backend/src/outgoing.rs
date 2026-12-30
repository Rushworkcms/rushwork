//! Everything the worker asks of other computers because somebody typed a name: DNS records and websites.
//! A name can point at our own network, so every address is checked before it is contacted.

use std::{
    net::{IpAddr, SocketAddr},
    pin::Pin,
    time::Duration,
};

use anyhow::Context;
use hickory_resolver::{
    Resolver,
    config::{NameServerConfig, ResolveHosts, ResolverConfig},
    net::runtime::TokioRuntimeProvider,
    proto::{
        dnssec::Proof,
        rr::{RData, RecordType},
    },
};
use ipnet::IpNet;
use reqwest::redirect::Policy;

const PATIENCE: Duration = Duration::from_secs(5);

type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What one resolver said about a TXT record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// Empty when the record does not exist.
    pub texts: Vec<String>,
    /// The signatures of the domain were checked here, not only reported by the resolver.
    pub signed: bool,
}

pub trait Dns: Send + Sync {
    /// One entry per resolver. `None` where a resolver did not answer or its signatures were wrong.
    fn texts<'a>(&'a self, name: &'a str) -> Later<'a, Vec<Option<Reply>>>;
    fn addresses<'a>(&'a self, host: &'a str) -> Later<'a, Option<Vec<IpAddr>>>;
}

pub struct Resolvers(Vec<Resolver<TokioRuntimeProvider>>);

impl Resolvers {
    pub fn new(addresses: &[IpAddr]) -> anyhow::Result<Self> {
        let one = |address: &IpAddr| {
            let config =
                ResolverConfig::from_name_servers(vec![NameServerConfig::udp_and_tcp(*address)]);
            let mut builder =
                Resolver::builder_with_config(config, TokioRuntimeProvider::default());
            let options = builder.options_mut();
            options.validate = true;
            options.cache_size = 0;
            options.timeout = PATIENCE;
            options.attempts = 2;
            options.use_hosts_file = ResolveHosts::Never;
            options.case_randomization = true;
            builder.build().context("Cannot prepare the DNS resolvers")
        };
        Ok(Self(
            addresses.iter().map(one).collect::<anyhow::Result<_>>()?,
        ))
    }
}

async fn ask(resolver: &Resolver<TokioRuntimeProvider>, name: &str) -> Option<Reply> {
    match resolver.lookup(format!("{name}."), RecordType::TXT).await {
        Ok(found) => {
            let mut signed = true;
            let mut texts = Vec::new();
            for record in found.answers() {
                match record.proof {
                    Proof::Secure => {}
                    Proof::Insecure => signed = false,
                    _ => return None,
                }
                if let RData::TXT(text) = &record.data {
                    let bytes = text.txt_data.concat();
                    texts.push(String::from_utf8_lossy(&bytes).into_owned());
                }
            }
            Some(Reply { texts, signed })
        }
        Err(error) if error.is_no_records_found() => Some(Reply {
            texts: Vec::new(),
            signed: false,
        }),
        Err(_) => None,
    }
}

impl Dns for Resolvers {
    fn texts<'a>(&'a self, name: &'a str) -> Later<'a, Vec<Option<Reply>>> {
        Box::pin(async move {
            let mut replies = Vec::with_capacity(self.0.len());
            for resolver in &self.0 {
                replies.push(ask(resolver, name).await);
            }
            replies
        })
    }

    fn addresses<'a>(&'a self, host: &'a str) -> Later<'a, Option<Vec<IpAddr>>> {
        Box::pin(async move {
            for resolver in &self.0 {
                if let Ok(found) = resolver.lookup_ip(format!("{host}.")).await {
                    return Some(found.iter().collect());
                }
            }
            None
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Right,
    /// There are TXT records, and none of them is ours.
    Other,
    Nothing,
    /// Counts as not checked, never as gone.
    NoAnswer,
    Disagree,
}

/// A signed answer decides alone. Without signatures all resolvers must say the same,
/// so lying to one of them is not enough.
pub fn verdict(replies: &[Option<Reply>], wanted: &str) -> Verdict {
    let judge = |reply: &Reply| {
        if reply.texts.iter().any(|text| text.trim() == wanted) {
            Verdict::Right
        } else if reply.texts.is_empty() {
            Verdict::Nothing
        } else {
            Verdict::Other
        }
    };
    if let Some(signed) = replies.iter().flatten().find(|reply| reply.signed) {
        return judge(signed);
    }
    let mut all = replies
        .iter()
        .map(|reply| reply.as_ref().map_or(Verdict::NoAnswer, judge));
    let Some(first) = all.next() else {
        return Verdict::NoAnswer;
    };
    let rest: Vec<_> = all.collect();
    if first == Verdict::NoAnswer || rest.contains(&Verdict::NoAnswer) {
        Verdict::NoAnswer
    } else if rest.iter().all(|other| *other == first) {
        first
    } else {
        Verdict::Disagree
    }
}

/// From the IANA registries of special addresses, IPv4 and IPv6.
const FORBIDDEN: &[&str] = &[
    "0.0.0.0/8",
    "10.0.0.0/8",
    "100.64.0.0/10",
    "127.0.0.0/8",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.0.0.0/24",
    "192.0.2.0/24",
    "192.88.99.0/24",
    "192.168.0.0/16",
    "198.18.0.0/15",
    "198.51.100.0/24",
    "203.0.113.0/24",
    "224.0.0.0/4",
    "240.0.0.0/4",
    "::/96",
    "::ffff:0:0/96",
    "64:ff9b::/96",
    "64:ff9b:1::/48",
    "100::/64",
    "100:0:0:1::/64",
    "2001::/23",
    "2001:db8::/32",
    "2002::/16",
    "3fff::/20",
    "5f00::/16",
    "fc00::/7",
    "fe80::/10",
    "fec0::/10",
    "ff00::/8",
];

pub fn is_public(address: IpAddr) -> bool {
    !FORBIDDEN.iter().any(|range| {
        // A range that cannot be read forbids everything.
        range
            .parse::<IpNet>()
            .map_or(true, |range| range.contains(&address))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreachable {
    NoAddress,
    /// At least one address is not a public one.
    Forbidden,
    NoAnswer,
}

/// A client that can reach this one host, at the addresses that were just checked, and nothing else.
/// `public` allows every address on the internet. `allowed` holds private networks that the person
/// who runs the server opened on purpose.
pub async fn client_for(
    dns: &dyn Dns,
    host: &str,
    port: u16,
    public: bool,
    allowed: &[IpNet],
    patience: Duration,
) -> Result<reqwest::Client, Unreachable> {
    let addresses = match host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        Ok(address) => vec![address],
        Err(_) => dns.addresses(host).await.unwrap_or_default(),
    };
    if addresses.is_empty() {
        return Err(Unreachable::NoAddress);
    }
    let fine = |address: &IpAddr| {
        (public && is_public(*address)) || allowed.iter().any(|network| network.contains(address))
    };
    if !addresses.iter().all(fine) {
        return Err(Unreachable::Forbidden);
    }
    let addresses: Vec<_> = addresses
        .into_iter()
        .map(|address| SocketAddr::new(address, port))
        .collect();
    reqwest::Client::builder()
        .resolve_to_addrs(host, &addresses)
        .redirect(Policy::none())
        .no_proxy()
        .timeout(patience)
        .user_agent("Rushwork")
        .build()
        .map_err(|_| Unreachable::NoAnswer)
}

/// Whether a website answers over HTTPS. Any status counts, and the body is not read.
pub async fn answers(dns: &dyn Dns, host: &str) -> Result<(), Unreachable> {
    let client = client_for(dns, host, 443, true, &[], PATIENCE).await?;
    match client.head(format!("https://{host}/")).send().await {
        Ok(_) => Ok(()),
        Err(_) => Err(Unreachable::NoAnswer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(texts: &[&str], signed: bool) -> Option<Reply> {
        Some(Reply {
            texts: texts.iter().map(|text| (*text).to_owned()).collect(),
            signed,
        })
    }

    #[test]
    fn one_lying_resolver_is_not_enough() {
        let mine = "token=a expiry=never";
        for (replies, expected) in [
            (
                vec![reply(&[mine], false), reply(&[mine], false)],
                Verdict::Right,
            ),
            (
                vec![reply(&[mine], false), reply(&[], false)],
                Verdict::Disagree,
            ),
            (vec![reply(&[mine], false), None], Verdict::NoAnswer),
            (vec![None, None], Verdict::NoAnswer),
            (vec![], Verdict::NoAnswer),
            (vec![reply(&[], false), reply(&[], false)], Verdict::Nothing),
            (
                vec![reply(&["x"], false), reply(&["y"], false)],
                Verdict::Other,
            ),
            // Signed, and checked here: nobody between us and the domain could have changed it.
            (vec![None, reply(&["x", mine], true)], Verdict::Right),
            (
                vec![reply(&[mine], false), reply(&["x"], true)],
                Verdict::Other,
            ),
        ] {
            assert_eq!(verdict(&replies, mine), expected, "{replies:?}");
        }
    }

    #[test]
    fn every_forbidden_range_is_forbidden_from_end_to_end() {
        for range in FORBIDDEN {
            let range: IpNet = range.parse().unwrap();
            assert!(!is_public(range.network()), "{range}");
            assert!(!is_public(range.broadcast()), "{range}");
        }
        for hidden in [
            "169.254.169.254",
            "::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
        ] {
            assert!(!is_public(hidden.parse().unwrap()), "{hidden}");
        }
        for public in [
            "1.1.1.1",
            "93.184.215.14",
            "2606:4700:4700::1111",
            "172.32.0.1",
        ] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
    }

    struct Names(Vec<IpAddr>);
    impl Dns for Names {
        fn texts<'a>(&'a self, _: &'a str) -> Later<'a, Vec<Option<Reply>>> {
            Box::pin(async { Vec::new() })
        }
        fn addresses<'a>(&'a self, _: &'a str) -> Later<'a, Option<Vec<IpAddr>>> {
            Box::pin(async { Some(self.0.clone()) })
        }
    }

    #[tokio::test]
    async fn private_addresses_are_never_contacted() {
        let ask = async |addresses: &[&str]| {
            let names = Names(addresses.iter().map(|text| text.parse().unwrap()).collect());
            client_for(&names, "www.example.com", 443, true, &[], PATIENCE)
                .await
                .err()
        };
        // One bad address among good ones is enough.
        assert_eq!(
            ask(&["1.1.1.1", "10.0.0.5"]).await,
            Some(Unreachable::Forbidden)
        );
        assert_eq!(ask(&["fd00::1"]).await, Some(Unreachable::Forbidden));
        assert_eq!(ask(&[]).await, Some(Unreachable::NoAddress));
        assert_eq!(ask(&["1.1.1.1"]).await, None);
        let names = Names(vec!["1.1.1.1".parse().unwrap()]);
        for typed in ["127.0.0.1", "[::1]"] {
            let result = client_for(&names, typed, 443, true, &[], PATIENCE)
                .await
                .err();
            assert_eq!(result, Some(Unreachable::Forbidden), "{typed}");
        }
    }

    /// Says another address each time, like a name server that belongs to an attacker.
    struct Turning(std::sync::Mutex<Vec<IpAddr>>);
    impl Dns for Turning {
        fn texts<'a>(&'a self, _: &'a str) -> Later<'a, Vec<Option<Reply>>> {
            Box::pin(async { Vec::new() })
        }
        fn addresses<'a>(&'a self, _: &'a str) -> Later<'a, Option<Vec<IpAddr>>> {
            Box::pin(async { self.0.lock().unwrap().pop().map(|address| vec![address]) })
        }
    }

    /// Sends the first text, and then the second one again and again.
    async fn talker(first: &'static str, then: &'static str) -> u16 {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    stream.write_all(first.as_bytes()).await?;
                    loop {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        stream.write_all(then.as_bytes()).await?;
                    }
                    #[expect(unreachable_code, reason = "names the error of this block")]
                    std::io::Result::Ok(())
                });
            }
        });
        port
    }

    const FINE: &str = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n";

    #[tokio::test]
    async fn the_checked_address_is_the_one_that_is_contacted() {
        let port = talker(FINE, "1\r\na\r\n").await;
        let here: IpAddr = "127.0.0.1".parse().unwrap();
        let allowed: IpNet = "127.0.0.1/32".parse().unwrap();
        // The first question is answered with the last of these.
        let names = Turning(std::sync::Mutex::new(vec![
            "10.0.0.5".parse().unwrap(),
            here,
        ]));
        let client = client_for(&names, "www.example.com", port, false, &[allowed], PATIENCE)
            .await
            .unwrap();
        for _ in 0..2 {
            let answer = client
                .get(format!("http://www.example.com:{port}/"))
                .send()
                .await;
            assert_eq!(answer.unwrap().status(), 200);
        }
        assert_eq!(names.0.lock().unwrap().len(), 1, "asked once");
    }

    #[tokio::test]
    async fn an_endless_answer_ends() {
        let allowed: IpNet = "127.0.0.1/32".parse().unwrap();
        let names = Names(vec!["127.0.0.1".parse().unwrap()]);
        let patience = Duration::from_millis(500);
        let ask = async |port| {
            let client = client_for(&names, "www.example.com", port, false, &[allowed], patience)
                .await
                .unwrap();
            let asked = client.get(format!("http://www.example.com:{port}/")).send();
            tokio::time::timeout(Duration::from_secs(5), asked)
                .await
                .expect("it waits for longer than its patience")
        };
        // The body never ends. Nobody reads it, so the status is there at once.
        let endless_body = talker(FINE, "1\r\na\r\n").await;
        assert_eq!(ask(endless_body).await.unwrap().status(), 200);
        let endless_headers = talker("HTTP/1.1 200 OK\r\nx: ", "a").await;
        assert!(ask(endless_headers).await.unwrap_err().is_timeout());
    }
}
