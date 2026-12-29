//! The words of every email. None of them repeats what somebody typed into a form:
//! otherwise strangers could send their own text through this server.

use time::{OffsetDateTime, UtcOffset, macros::format_description};
use url::Url;

use super::outbox::{AccessChange, ProjectNews, TwoStepChange};

pub struct Letter {
    pub subject: String,
    pub text: String,
    pub html: String,
}

struct Words<'a> {
    title: &'a str,
    before: &'a [&'a str],
    button: &'a str,
    /// Path and token, added to the public address from the settings. The request never decides it.
    link: String,
    after: &'a [&'a str],
}

pub struct Site<'a> {
    pub name: &'a str,
    pub url: &'a Url,
}

impl Site<'_> {
    fn write(&self, words: Words<'_>) -> Letter {
        let link = format!("{}{}", self.url, words.link);
        let host = self.url.host_str().unwrap_or_default();
        let sent_by = format!("Sent by the Rushwork installation at {host}.");

        let mut text = vec![words.title.to_owned()];
        text.extend(words.before.iter().map(|line| (*line).to_owned()));
        text.push(format!("{}:\n{link}", words.button));
        text.extend(words.after.iter().map(|line| (*line).to_owned()));
        text.push(sent_by.clone());

        let paragraph = |line: &&str| {
            format!(
                "<p style=\"margin:0 0 20px\">{}</p>",
                escape(line).replace('\n', "<br>")
            )
        };
        let muted = "margin:0 0 20px;color:#5c5c5c;font-size:13px";
        let html = format!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title></head>\
             <body style=\"margin:0;padding:40px 24px;background:#ffffff;color:#171717;font:15px/1.5 system-ui,sans-serif\">\
             <div style=\"max-width:480px;margin:0 auto\">\
             <p style=\"margin:0 0 28px;font-weight:600\">{name}</p>\
             <h1 style=\"margin:0 0 20px;font-size:24px;line-height:1.2\">{title}</h1>{before}\
             <p style=\"margin:0 0 20px\"><a href=\"{link}\" style=\"display:inline-block;padding:12px 16px;border-radius:6px;background:#171717;color:#ffffff;text-decoration:none\">{button}</a></p>\
             <p style=\"{muted}\">The button opens {host}. If it does not work, copy this address into your browser:<br><span style=\"word-break:break-all\">{link}</span></p>\
             {after}<p style=\"{muted};border-top:1px solid #e5e5e5;padding-top:16px\">{sent_by}</p></div></body></html>",
            title = escape(words.title),
            name = escape(self.name),
            before = words.before.iter().map(paragraph).collect::<String>(),
            link = escape(&link),
            button = escape(words.button),
            host = escape(host),
            after = words.after.iter().map(paragraph).collect::<String>(),
            sent_by = escape(&sent_by),
        );
        Letter {
            subject: words.title.to_owned(),
            text: text.join("\n\n"),
            html,
        }
    }

    pub fn confirm_registration(&self, token: &str) -> Letter {
        self.write(Words {
            title: "Confirm your email",
            before: &["Someone used this address to create a Rushwork account. If it was you, confirm it with the password you chose."],
            button: "Confirm email",
            link: format!("confirm-email#{token}"),
            after: &["The link works once, for 24 hours. If it was not you, ignore this message and no account is created."],
        })
    }

    pub fn confirm_address(&self, token: &str) -> Letter {
        self.write(Words {
            title: "Confirm your email",
            before: &["This address belongs to the owner of this Rushwork installation. Confirm it with your password. Until then, a forgotten password cannot be reset by email."],
            button: "Confirm email",
            link: format!("confirm-email#{token}"),
            after: &["The link works once, for 24 hours. If you do not know this installation, ignore this message."],
        })
    }

    pub fn already_have_account(&self) -> Letter {
        self.write(Words {
            title: "You already have an account",
            before: &["Someone tried to use this address for a new Rushwork account, but it already has one. Nothing changed."],
            button: "Sign in",
            link: "sign-in".into(),
            after: &["If it was you and you forgot the password, use the reset link on the sign-in page."],
        })
    }

    pub fn reset(&self, token: &str) -> Letter {
        self.write(Words {
            title: "Choose a new password",
            before: &["Someone asked to reset the password for this address."],
            button: "Choose new password",
            link: format!("reset-password#{token}"),
            after: &["The link works once, for 30 minutes. If it was not you, ignore this message. Your password stays as it is."],
        })
    }

    pub fn password_changed(&self, at: OffsetDateTime, device: &str) -> Letter {
        self.write(Words {
            title: "Your password was changed",
            before: &[&format!(
                "The password of your Rushwork account was changed on {}. Device: {device}. Your other devices were signed out.",
                day(at)
            )],
            button: "It was not me",
            link: "forgot-password".into(),
            after: &[
                "If you did this, you need to do nothing.",
                "Passkeys and connected accounts still open your account. If somebody else was in it, look through them under Security.",
            ],
        })
    }

    pub fn new_device(&self, at: OffsetDateTime, device: &str, address: &str) -> Letter {
        self.write(Words {
            title: "New sign-in to your account",
            before: &[
                "Your account was opened on a device we have not seen before.",
                &format!("{device}\nAddress {address}\n{}", day(at)),
            ],
            button: "It was not me",
            link: "forgot-password".into(),
            after: &["If this was you, you need to do nothing."],
        })
    }

    pub fn access(&self, change: AccessChange, at: OffsetDateTime, device: &str) -> Letter {
        let (title, what) = match change {
            AccessChange::PasskeyAdded => (
                "A passkey was added".to_owned(),
                "It opens your Rushwork account without the password and without a two-step code.".to_owned(),
            ),
            AccessChange::PasskeyRemoved => (
                "A passkey was removed".to_owned(),
                "It no longer opens your Rushwork account.".to_owned(),
            ),
            AccessChange::Connected { provider } => (
                format!("A {} account was connected", provider.name()),
                "It opens your Rushwork account in place of the password. Two-step codes are still asked, if you use them.".to_owned(),
            ),
            AccessChange::Disconnected { provider } => (
                format!("Your {} account was disconnected", provider.name()),
                "It no longer opens your Rushwork account.".to_owned(),
            ),
        };
        self.write(Words {
            title: &title,
            before: &[&what, &format!("{device}\n{}", day(at))],
            button: "See your security settings",
            link: "account/security".into(),
            after: &["If you did this, you need to do nothing. If not, remove what you do not know there, change your password and sign out your other devices."],
        })
    }

    pub fn two_step(&self, change: TwoStepChange, at: OffsetDateTime, device: &str) -> Letter {
        use TwoStepChange::*;
        let (title, what) = match change {
            TurnedOn => (
                "Two-step codes are on",
                "Signing in to your Rushwork account now needs a code from your authenticator app. Your other devices were signed out.",
            ),
            AppReplaced => (
                "Your authenticator app was replaced",
                "Codes from the old app and your old recovery codes no longer work. Your other devices were signed out.",
            ),
            TurnedOff => (
                "Two-step codes are off",
                "Your Rushwork account is now protected by your password alone. Your other devices were signed out.",
            ),
            ResetOnServer => (
                "Your two-step codes were removed",
                "Someone who runs this server removed the authenticator app and the recovery codes from your account. You were signed out on every device.",
            ),
            CodesRenewed => (
                "You have new recovery codes",
                "Someone who is signed in to your account made 10 new recovery codes. The old ones no longer work.",
            ),
            RecoveryCodeUsed => (
                "A recovery code was used",
                "Someone used your password and one of your recovery codes to get into your account. That code does not work again.",
            ),
            CodesRefused => (
                "Someone knows your password",
                "Someone typed your password and then five wrong two-step codes. They did not get in.",
            ),
        };
        let after: &[&str] = match change {
            CodesRefused => {
                &["If this was you, you need to do nothing. If not, choose a new password now."]
            }
            _ => &["If you did this, you need to do nothing."],
        };
        self.write(Words {
            title,
            before: &[what, &format!("{device}\n{}", day(at))],
            button: if matches!(change, CodesRefused) {
                "Choose new password"
            } else {
                "It was not me"
            },
            link: "forgot-password".into(),
            after,
        })
    }

    pub fn confirm_new_address(&self, token: &str) -> Letter {
        self.write(Words {
            title: "Confirm your new email",
            before: &["Someone asked to use this address for their Rushwork account. If it was you, open the link in the browser where you are signed in."],
            button: "Use this address",
            link: format!("change-email#{token}"),
            after: &["The link works once, for 24 hours. If it was not you, ignore this message and nothing changes."],
        })
    }

    pub fn email_change_warning(&self, token: &str) -> Letter {
        self.write(Words {
            title: "Your email is about to change",
            before: &["Someone who is signed in to your Rushwork account asked to use another address for it. This happens as soon as the new address is confirmed."],
            button: "Stop the change",
            link: format!("stop-email-change#{token}"),
            after: &["If this was you, you need to do nothing. If not, stop the change first and then choose a new password."],
        })
    }

    pub fn invitation(&self, project: &str, sender: &str, role: &str, token: &str) -> Letter {
        let (project, sender) = (harmless(project, "a project"), harmless(sender, "Someone"));
        self.write(Words {
            title: &format!("Join {project}"),
            before: &[&format!(
                "{sender} invites you to work on {project} as {}.",
                harmless(role, "a member")
            )],
            button: "See the invitation",
            link: format!("invitation#{token}"),
            after: &["The link works once, for 7 days, and only for this address. If you do not know the sender, ignore this message."],
        })
    }

    pub fn project(&self, news: ProjectNews, name: &str, slug: &str, at: OffsetDateTime) -> Letter {
        use ProjectNews::*;
        let name = harmless(name, "Your project");
        let at = day(at);
        let (title, what, button, page) = match news {
            Deleted => (
                format!("{name} was deleted"),
                format!(
                    "An owner deleted {name} on {at}. It is closed for everyone, and its API keys stopped. An owner can restore it for 30 days. After that, everything in it is erased for good."
                ),
                "Open deleted projects",
                "projects".to_owned(),
            ),
            Suspended => (
                format!("{name} was suspended"),
                format!(
                    "The person who runs this server closed {name} on {at}. Nothing was erased. Ask them to open it again."
                ),
                "Open your projects",
                "projects".to_owned(),
            ),
            Opened => (
                format!("{name} is open again"),
                format!(
                    "The person who runs this server opened {name} again on {at}. Its API keys work too."
                ),
                "Open the project",
                format!("projects/{slug}"),
            ),
            WebsiteVerified => (
                "Your website is verified".to_owned(),
                format!(
                    "Rushwork found the DNS record for a website of {name}. Its pages can read content now. Leave the record where it is."
                ),
                "Open websites",
                format!("projects/{slug}/websites"),
            ),
            WebsiteMissing => (
                "A DNS record is gone".to_owned(),
                format!(
                    "Rushwork no longer finds the DNS record for a website of {name}. If it does not come back within 7 days, pages on that website cannot read content any more."
                ),
                "See what to fix",
                format!("projects/{slug}/websites"),
            ),
            WebsiteEnded => (
                "A website lost its access".to_owned(),
                format!(
                    "The DNS record for a website of {name} was gone for 7 days, so its pages cannot read content any more. If the name is still yours, get a new record."
                ),
                "Open websites",
                format!("projects/{slug}/websites"),
            ),
            KeyEndsSoon => (
                "An API key ends in 14 days".to_owned(),
                format!(
                    "An API key of {name} stops working in 14 days. Replace it before that, or programs that use it get no more content."
                ),
                "Open API keys",
                format!("projects/{slug}/keys"),
            ),
            KeyEndsTomorrow => (
                "An API key ends tomorrow".to_owned(),
                format!(
                    "An API key of {name} stops working within one day. Replace it now, or programs that use it get no more content."
                ),
                "Open API keys",
                format!("projects/{slug}/keys"),
            ),
            WebhookOff => (
                "A webhook was switched off".to_owned(),
                format!(
                    "Rushwork stopped a webhook of {name} on {at}, because the other side no longer takes messages. Programs behind it do not hear about changes. Once it answers again, switch it on."
                ),
                "Open webhooks",
                format!("projects/{slug}/webhooks"),
            ),
            PlanFailed => (
                "A planned change did not happen".to_owned(),
                format!(
                    "Something in {name} was planned for {at} and could not be done. Websites show what they showed before. The list of plans says why."
                ),
                "Open the plans",
                format!("projects/{slug}/plans"),
            ),
        };
        self.write(Words {
            title: &title,
            before: &[&what],
            button,
            link: page,
            after: &["You get this because you own the project."],
        })
    }
}

/// Names were typed by people, and an invitation goes to strangers. One that could be read as a link is left out,
/// so nobody can send advertising through this server.
fn harmless<'a>(name: &'a str, instead: &'a str) -> &'a str {
    let link = name.contains(['/', '@', ':'])
        || name
            .split('.')
            .skip(1)
            .any(|rest| rest.starts_with(char::is_alphanumeric));
    if link { instead } else { name }
}

fn day(at: OffsetDateTime) -> String {
    let format =
        format_description!("[day padding:none] [month repr:long] [year] at [hour]:[minute] UTC");
    at.to_offset(UtcOffset::UTC)
        .format(format)
        .unwrap_or_default()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_use_the_public_address_and_the_name_cannot_add_html() {
        let url = Url::parse("https://cms.example.com").unwrap();
        let site = Site {
            name: "<b>North</b>",
            url: &url,
        };
        let letter = site.reset("TOKEN");
        assert!(
            letter
                .text
                .contains("https://cms.example.com/reset-password#TOKEN")
        );
        assert!(
            letter
                .html
                .contains("href=\"https://cms.example.com/reset-password#TOKEN\"")
        );
        assert!(!letter.html.contains("<b>") && letter.html.contains("&lt;b&gt;North"));
    }

    #[test]
    fn a_name_that_is_a_link_is_not_sent_to_strangers() {
        let url = Url::parse("https://cms.example.com").unwrap();
        let site = Site {
            name: "Rushwork",
            url: &url,
        };
        for name in ["win-now.example", "http:spam", "a/b", "mail me@example.com"] {
            let letter = site.invitation(name, name, "Editor", "TOKEN");
            assert!(!letter.text.contains(name), "{name}");
        }
        let letter = site.invitation("Example site", "J. Doe", "Editor", "TOKEN");
        assert!(
            letter
                .text
                .contains("J. Doe invites you to work on Example site as Editor.")
        );
    }

    #[test]
    fn times_read_like_a_sentence() {
        let at = time::macros::datetime!(2026-12-09 07:05 +3);
        assert_eq!(day(at), "9 December 2026 at 04:05 UTC");
    }
}
