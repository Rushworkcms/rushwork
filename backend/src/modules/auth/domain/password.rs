//! NIST SP 800-63B-4: length matters, symbol rules and forced changes do not.

use secrecy::{ExposeSecret, SecretString};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

const SHORTEST: usize = 15;
const LONGEST: usize = 128;
/// At least this many characters must be left once everything easy to guess is taken out.
const OWN_CHARACTERS: usize = 6;

const EASY: &[&str] = &[
    "qwertyuiop",
    "asdfghjkl",
    "zxcvbnm",
    "qwertzuiop",
    "azertyuiop",
    "abcdefghijklmnopqrstuvwxyz",
    "correcthorsebatterystaple",
    "password",
    "passwort",
    "motdepasse",
    "contrasena",
    "passphrase",
    "letmein",
    "iloveyou",
    "welcome",
    "administrator",
    "changeme",
    "football",
    "baseball",
    "superman",
    "sunshine",
    "princess",
    "trustno",
    "starwars",
    "whatever",
    "rushwork",
    "monkey",
    "dragon",
    "master",
    "shadow",
    "secret",
    "qwerty",
    "azerty",
    "asdf",
    "zxcv",
    "abcdef",
    "login",
    "admin",
    "hello",
    "test",
    "abc",
];

/// The same characters can be stored in several ways. This picks one, so a password works from every keyboard.
pub fn normalize(password: &SecretString) -> Zeroizing<String> {
    Zeroizing::new(password.expose_secret().nfc().collect())
}

/// `about` holds words an attacker would try first: the name, the email, the site.
pub fn check(password: &str, about: &[&str]) -> Result<(), &'static str> {
    match password.chars().count() {
        0 => return Err("required"),
        1..SHORTEST => return Err("too_short"),
        SHORTEST..=LONGEST => {}
        _ => return Err("too_long"),
    }

    let plain = |text: &str| -> String {
        text.chars()
            .filter(|letter| letter.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let mut words: Vec<String> = about
        .iter()
        .flat_map(|text| text.split(|letter: char| !letter.is_alphanumeric()))
        .map(plain)
        .filter(|word| word.chars().count() >= 3)
        .chain(EASY.iter().map(|word| (*word).to_owned()))
        .collect();
    words.sort_by_key(|word| std::cmp::Reverse(word.len()));

    // Once as typed, and once without spaces and symbols, so "pass-word" is still "password".
    let typed = Zeroizing::new(password.to_lowercase());
    let bare = Zeroizing::new(plain(password));
    if is_easy(&typed, &words) || is_easy(&bare, &words) {
        return Err("too_common");
    }
    Ok(())
}

/// Takes the known words out and looks at what is left. Repeated and counted-up characters do not count.
fn is_easy(password: &str, words: &[String]) -> bool {
    let mut rest = Zeroizing::new(password.to_owned());
    for word in words {
        *rest = rest.replace(word.as_str(), "");
    }
    let mut own = 0;
    let mut before = None;
    for letter in rest.chars() {
        let step = before.map(|last: char| u32::from(letter).abs_diff(u32::from(last)));
        if !matches!(step, Some(0 | 1)) && !letter.is_whitespace() {
            own += 1;
        }
        before = Some(letter);
    }
    let different = rest.chars().collect::<std::collections::HashSet<_>>().len();
    own < OWN_CHARACTERS || different < OWN_CHARACTERS
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABOUT: &[&str] = &[
        "Maria Example",
        "maria.example@studio-north.com",
        "cms.example.com",
    ];

    #[test]
    fn accepts_long_and_unusual() {
        for good in [
            "velvet anchor tumbles north",
            "lampe-fromage-bicyclette",
            "Zoë läuft über 7 Brücken",
            "我的猫喜欢在下雨天睡觉而且从来不吃鱼",
            "kX9#vQ2!mZ7@pL4$w",
        ] {
            assert_eq!(check(good, ABOUT), Ok(()), "{good}");
        }
    }

    #[test]
    fn refuses_short_long_and_easy() {
        assert_eq!(check("", ABOUT), Err("required"));
        assert_eq!(check("kX9#vQ2!mZ7@pL", ABOUT), Err("too_short"));
        assert_eq!(check(&"kX9#vQ2!mZ7@pL4$".repeat(9), ABOUT), Err("too_long"));
        for easy in [
            "aaaaaaaaaaaaaaaaaaaa",
            "123456789012345678",
            "passwordpassword1!",
            "Password123456789!",
            "qwertyuiopasdfghjkl",
            "abcabcabcabcabcabc",
            "correct horse battery staple",
            "MariaExample2026",
            "studio-north-studio-north",
            "RushworkRushwork1",
            "121212121212121212",
        ] {
            assert_eq!(check(easy, ABOUT), Err("too_common"), "{easy}");
        }
    }

    #[test]
    fn the_same_characters_from_another_keyboard_match() {
        let one = normalize(&"caf\u{e9} caf\u{e9} caf\u{e9}".to_owned().into());
        let two = normalize(&"cafe\u{301} cafe\u{301} cafe\u{301}".to_owned().into());
        assert_eq!(*one, *two);
    }
}
