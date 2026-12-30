//! An invitation gives no more than its sender still has when it is accepted.

use secrecy::SecretString;

use super::{
    dto::{Accept, InvitationDetails, Visitor},
    store::{self, Waiting},
};
use crate::{
    App,
    error::Error,
    form::Form,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::{
            application::{link_token, new_password, sign_in},
            domain::{
                fields::{self, Email},
                ids::UserId,
                token::Token,
            },
            handlers::Current,
            infrastructure::accounts::{self, NewUser},
        },
        installation,
        projects::{
            access::{ProjectDb, State, known, needs_two_step},
            permission::Permission,
            store as projects,
        },
    },
};

struct Open {
    db: ProjectDb,
    project: projects::Project,
    waiting: Waiting,
    role: store::RoleRow,
    email: Email,
}

/// Every reason to refuse gives the same answer.
async fn open(app: &App, token: &Token) -> Result<Open, Error> {
    let project = store::project_of(&app.database, token)
        .await?
        .ok_or(Error::LinkInvalid)?;
    let mut db = ProjectDb::open(&app.database, project).await?;
    let project = projects::hold(&mut db).await?.ok_or(Error::LinkInvalid)?;
    let waiting = store::waiting(&mut db, token)
        .await?
        .ok_or(Error::LinkInvalid)?;
    let role = store::role(&mut db, waiting.role_id)
        .await?
        .ok_or(Error::LinkInvalid)?;

    let sender = projects::membership(&mut db, waiting.sender)
        .await?
        .ok_or(Error::LinkInvalid)?;
    let sender_has = known(&sender.permissions);
    let still_allowed = sender.owner
        || (sender_has.contains(&Permission::MembersInvite)
            && sender_has.is_superset(&role.permissions()));
    if project.state() != State::Active || !still_allowed || role.owner {
        return Err(Error::LinkInvalid);
    }
    let email = Email::parse(&waiting.email).map_err(|_| Error::Internal)?;
    Ok(Open {
        db,
        project,
        waiting,
        role,
        email,
    })
}

async fn visitor(
    db: &mut ProjectDb,
    email: &Email,
    current: Option<&Current>,
) -> Result<(Visitor, Option<UserId>), Error> {
    let account = accounts::find(&mut **db, email).await?;
    Ok(match (current, account) {
        (Some(current), Some(account)) if current.user == account => {
            (Visitor::Ready, Some(account))
        }
        (Some(_), _) => (Visitor::OtherAddress, None),
        (None, Some(_)) => (Visitor::SignIn, None),
        (None, None) => (Visitor::NewAccount, None),
    })
}

pub async fn inspect(
    app: &App,
    token: &SecretString,
    current: Option<&Current>,
) -> Result<InvitationDetails, Error> {
    let mut open = open(app, &link_token(token)?).await?;
    let (visitor, _) = visitor(&mut open.db, &open.email, current).await?;
    Ok(InvitationDetails {
        needs_two_step: needs_two_step(false, &open.role.permissions()),
        project: open.project.name,
        role: open.role.name,
        invited_by: open.waiting.sender_name,
        address: masked(&open.email.shown),
        visitor,
    })
}

pub struct Accepted {
    pub project: String,
    /// Only when an account was made here.
    pub signed_in: Option<sign_in::SignedIn>,
}

pub async fn accept(
    app: &App,
    client: &Client,
    current: Option<&Current>,
    input: Accept,
) -> Result<Accepted, Error> {
    let token = link_token(&input.token)?;
    let mut found = open(app, &token).await?;
    let (visitor, account) = visitor(&mut found.db, &found.email, current).await?;
    let new = match visitor {
        Visitor::Ready => None,
        Visitor::OtherAddress => {
            return Err(Error::Conflict(
                "other_address",
                "This invitation is for another address.",
            ));
        }
        Visitor::SignIn => return Err(Error::NotSignedIn),
        Visitor::NewAccount => {
            // No connection may wait while the password is hashed, so the invitation is opened again afterwards.
            let email = found.email.clone();
            drop(found);
            let new = new_account(app, &email, &input).await?;
            found = open(app, &token).await?;
            Some(new)
        }
    };

    let mut open = found;
    if !store::delete_invitation(&mut open.db, open.waiting.id).await? {
        return Err(Error::LinkInvalid);
    }
    let user = match (&new, account) {
        (Some((user, name, hash)), _) => {
            let new = NewUser {
                id: *user,
                name,
                email: &open.email,
                hash,
                installation_owner: false,
                // The link arrived at this address, so it is confirmed.
                email_confirmed: true,
            };
            if !accounts::create(&mut open.db, new).await? {
                return Err(Error::NotSignedIn);
            }
            accounts::forget_registrations(&mut open.db, &open.email).await?;
            audit::record(
                &mut open.db,
                client,
                Action::AccountCreated,
                Some(*user),
                Some(*user),
            )
            .await?;
            *user
        }
        (None, Some(user)) => {
            accounts::confirm_email(&mut open.db, user).await?;
            user
        }
        (None, None) => return Err(Error::Internal),
    };
    store::add_member(&mut open.db, user, open.waiting.role_id).await?;
    audit::record_in(
        &mut open.db,
        client,
        Action::MemberJoined,
        Some(user),
        ("user", user.0),
    )
    .await?;
    let signed_in = if new.is_some() {
        Some(sign_in::open(app, &mut open.db, client, user, 1, None, false).await?)
    } else {
        None
    };
    open.db.commit().await?;
    Ok(Accepted {
        project: open.project.slug,
        signed_in,
    })
}

async fn new_account(
    app: &App,
    email: &Email,
    input: &Accept,
) -> Result<
    (
        UserId,
        String,
        crate::modules::auth::infrastructure::hasher::StoredHash,
    ),
    Error,
> {
    let site = installation::read(&app.database).await?.public_name;
    let mut form = Form::default();
    let typed = input.name.as_deref().unwrap_or_default();
    let name = form.read("name", fields::name(typed));
    let empty = SecretString::default();
    let password = input.password.as_ref().unwrap_or(&empty);
    let password = new_password(app, &site, password, &[typed, &email.shown]).await;
    let password = form.read("password", password);
    let (Some(name), Some(password)) = (name, password) else {
        return Err(form.refuse());
    };
    let user = UserId::new();
    let hash = app.hasher.hash(password, user.0).await?;
    Ok((user, name, hash))
}

pub async fn decline(app: &App, client: &Client, token: &SecretString) -> Result<(), Error> {
    let mut open = open(app, &link_token(token)?).await?;
    if !store::delete_invitation(&mut open.db, open.waiting.id).await? {
        return Err(Error::LinkInvalid);
    }
    let target = ("invitation", open.waiting.id.0);
    audit::record_in(
        &mut open.db,
        client,
        Action::InvitationDeclined,
        None,
        target,
    )
    .await?;
    open.db.commit().await
}

/// Enough to recognize your own address, too little to learn somebody else's.
fn masked(email: &str) -> String {
    let (name, domain) = email.split_once('@').unwrap_or((email, ""));
    let shown = if name.chars().count() > 3 { 2 } else { 1 };
    let start: String = name.chars().take(shown).collect();
    format!("{start}***@{domain}")
}

#[cfg(test)]
mod tests {
    use super::masked;

    #[test]
    fn a_masked_address_hides_most_of_the_name() {
        assert_eq!(masked("new.editor@example.com"), "ne***@example.com");
        assert_eq!(masked("a@example.com"), "a***@example.com");
    }
}
