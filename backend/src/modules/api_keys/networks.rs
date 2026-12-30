//! The networks from which a secret key works.

use std::net::IpAddr;

use ipnet::{IpNet, Ipv4Net};

/// How many networks one key can have.
pub const MOST: usize = 20;

/// An address or a network. `203.0.113.7/24` becomes the network that it is in, `203.0.113.0/24`.
fn one(text: &str) -> Result<IpNet, &'static str> {
    let text = text.trim();
    let network = match text.parse::<IpAddr>() {
        Ok(address) => IpNet::from(address.to_canonical()),
        Err(_) => text.parse::<IpNet>().map_err(|_| "invalid_network")?,
    };
    // Requests are compared in the short form of IPv4, so a network in the long form would never fit one.
    let network = match network {
        IpNet::V6(long) if long.prefix_len() >= 96 => match long.addr().to_ipv4_mapped() {
            Some(address) => Ipv4Net::new(address, long.prefix_len() - 96)
                .map_err(|_| "invalid_network")?
                .into(),
            None => network,
        },
        _ => network,
    };
    // It looks like a list and protects nothing. No list says the same honestly.
    if network.prefix_len() == 0 {
        return Err("every_address");
    }
    Ok(network.trunc())
}

pub fn read(texts: &[String]) -> Result<Vec<IpNet>, &'static str> {
    if texts.len() > MOST {
        return Err("too_many");
    }
    let mut networks: Vec<IpNet> = Vec::with_capacity(texts.len());
    for text in texts {
        let network = one(text)?;
        if !networks.contains(&network) {
            networks.push(network);
        }
    }
    Ok(networks)
}

/// A single address without its `/32` or `/128`, the way people write it.
pub fn shown(network: &IpNet) -> String {
    if network.prefix_len() == network.max_prefix_len() {
        network.addr().to_string()
    } else {
        network.to_string()
    }
}

/// An empty list means every address.
pub fn allow(networks: &[IpNet], address: IpAddr) -> bool {
    networks.is_empty() || networks.iter().any(|network| network.contains(&address))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_all(texts: &[&str]) -> Result<Vec<String>, &'static str> {
        let texts: Vec<String> = texts.iter().map(|text| (*text).to_owned()).collect();
        Ok(read(&texts)?.iter().map(shown).collect())
    }

    #[test]
    fn a_list_is_brought_into_one_form() {
        assert_eq!(
            read_all(&[
                " 203.0.113.7 ",
                "203.0.113.7/24",
                "203.0.113.0/24",
                "2001:DB8::1",
                "2001:db8:1::/48",
                "::ffff:198.51.100.7",
                "::ffff:198.51.100.0/120",
            ]),
            Ok([
                "203.0.113.7",
                "203.0.113.0/24",
                "2001:db8::1",
                "2001:db8:1::/48",
                "198.51.100.7",
                "198.51.100.0/24",
            ]
            .map(str::to_owned)
            .to_vec())
        );
    }

    #[test]
    fn what_is_no_network_is_refused() {
        for wrong in [
            "",
            "203.0.113.300",
            "203.0.113",
            "203.0.113.7/33",
            "0x7f.1",
            "203.0.113.007",
            "www.example.com",
            "203.0.113.7:443",
            "203.0.113.0-203.0.113.9",
            "2001:db8::/129",
        ] {
            assert_eq!(read_all(&[wrong]), Err("invalid_network"), "{wrong}");
        }
        for wrong in ["0.0.0.0/0", "::/0", "203.0.113.7/0", "::ffff:0.0.0.0/96"] {
            assert_eq!(read_all(&[wrong]), Err("every_address"), "{wrong}");
        }
        let many = |count: usize| -> Vec<String> {
            (0..count).map(|last| format!("203.0.113.{last}")).collect()
        };
        assert_eq!(read(&many(MOST)).map(|list| list.len()), Ok(MOST));
        assert_eq!(read(&many(MOST + 1)), Err("too_many"));
    }

    #[test]
    fn only_the_networks_of_the_list_get_in() {
        let list = read(&["203.0.113.0/24".into(), "2001:db8::/32".into()]).unwrap();
        for (address, inside) in [
            ("203.0.113.255", true),
            ("203.0.114.0", false),
            ("2001:db8:ffff::1", true),
            ("2001:db9::1", false),
        ] {
            assert_eq!(allow(&list, address.parse().unwrap()), inside, "{address}");
        }
        assert!(allow(&[], "198.51.100.1".parse().unwrap()));
    }
}
