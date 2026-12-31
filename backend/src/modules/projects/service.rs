use rand::{TryRng, rngs::SysRng};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use super::{
    access::{Member, ProjectDb},
    dto::CreateProject,
    ids::ProjectId,
    store,
};
use crate::{
    App,
    error::Error,
    form::Form,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::domain::{fields, ids::UserId},
        collaboration, content, media, websites,
    },
    workers::outbox::{self, Mail, ProjectNews, Task},
};

/// Without letters and digits that look alike.
const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";

/// Small letters from a to z and digits, with single hyphens between them. Empty when nothing fits.
pub fn words(name: &str, longest: usize) -> String {
    let mut words = String::new();
    for letter in name.nfd().filter(|letter| !is_combining_mark(*letter)) {
        if letter.is_ascii_alphanumeric() {
            words.push(letter.to_ascii_lowercase());
        } else if !words.is_empty() && !words.ends_with('-') {
            words.push('-');
        }
        if words.len() == longest {
            break;
        }
    }
    words.trim_end_matches('-').to_owned()
}

/// The name, and always four random characters. If only taken names got them, anyone could find out which exist.
fn slug(name: &str) -> Result<String, Error> {
    let slug = words(name, 40);
    let slug = if slug.is_empty() { "project" } else { &slug };

    let mut random = [0; 4];
    SysRng
        .try_fill_bytes(&mut random)
        .map_err(|_| Error::Internal)?;
    let end: String = random
        .iter()
        .filter_map(|byte| LETTERS.get(usize::from(byte % 32)))
        .map(|letter| char::from(*letter))
        .collect();
    Ok(format!("{slug}-{end}"))
}

/// The project with its roles, its first owner, its environments and its first website. All of it, or nothing.
pub async fn create(
    app: &App,
    client: &Client,
    user: UserId,
    input: &CreateProject,
) -> Result<String, Error> {
    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let host = match input.website.as_deref().map(str::trim) {
        None | Some("") => Some(None),
        Some(text) => form.read("website", websites::host::parse(text)).map(Some),
    };
    let description = form.read(
        "description",
        content::handlers::sentence(&input.description),
    );
    let origin = input.preview_origin.as_deref().map(str::trim);
    let origin = match origin.map(|origin| origin.trim_end_matches('/')) {
        None | Some("") => Ok(None),
        Some(origin) if websites::host::is_localhost(origin) => Ok(Some(origin)),
        Some(_) => Err("not_localhost"),
    };
    let origin = form.read("preview_origin", origin);
    let (Some(name), Some(host), Some(description), Some(origin)) =
        (name, host, description, origin)
    else {
        return Err(form.refuse());
    };

    let mut db = ProjectDb::open(&app.database, ProjectId::new()).await?;
    let mut address = slug(&name)?;
    for _ in 0..5 {
        if store::create(&mut db, &address, &name, &description).await? {
            break;
        }
        address = slug(&name)?;
    }
    let owner = collaboration::store::add_starting_roles(&mut db).await?;
    collaboration::store::add_member(&mut db, user, owner).await?;
    content::types::add_starting_language(&mut db).await?;
    let production =
        websites::store::add_starting_environments(&mut db, input.staging, origin).await?;
    if let Some(host) = host {
        let website = websites::store::add(&mut db, production, &host, "").await?;
        let website = website.ok_or(Error::Internal)?;
        let project = db.project;
        outbox::add_task(&mut db, Task::CheckWebsite { project, website }, None).await?;
    }
    let id = db.project.0;
    audit::record_in(
        &mut db,
        client,
        Action::ProjectCreated,
        Some(user),
        ("project", id),
    )
    .await?;
    db.commit().await?;
    Ok(address)
}

/// Tells every owner. Whoever did it gets the same letter, in case it was not them.
pub async fn tell_owners(db: &mut ProjectDb, news: ProjectNews) -> Result<(), Error> {
    let project = db.project;
    for (user, _) in store::owners(db).await? {
        let mail = Mail::Project {
            project,
            user,
            news,
        };
        outbox::add(db, mail).await?;
    }
    Ok(())
}

/// Tells the person who set something up, or the owners when that person is not here any more.
pub async fn tell_whoever(
    db: &mut ProjectDb,
    user: Option<UserId>,
    news: ProjectNews,
) -> Result<(), Error> {
    let project = db.project;
    if let Some(user) = user
        && store::membership(db, user).await?.is_some()
    {
        let mail = Mail::Project {
            project,
            user,
            news,
        };
        return outbox::add(db, mail).await;
    }
    tell_owners(db, news).await
}

pub async fn delete(member: &Member) -> Result<time::OffsetDateTime, Error> {
    let mut db = member.db().await?;
    let erase_at = store::delete(&mut db, member.user())
        .await?
        .ok_or(Error::NotFound)?;
    collaboration::store::cancel_invitations(&mut db).await?;
    let project = db.project;
    outbox::add_task(&mut db, Task::EraseProject { project }, Some(erase_at)).await?;
    tell_owners(&mut db, ProjectNews::Deleted).await?;
    member
        .record(&mut db, Action::ProjectDeleted, ("project", project.0))
        .await?;
    db.commit().await?;
    Ok(erase_at)
}

/// Runs 30 days after the deletion. Does nothing if the project was restored.
pub async fn erase(database: &sqlx::PgPool, project: ProjectId) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let files = media::store::all(&mut db).await?;
    let copies = media::moves::all(&mut db).await?;
    if store::erase(&mut db).await? {
        media::service::erase(&mut db, &files).await?;
        for (bucket, files) in copies {
            media::service::erase_keys(&mut db, bucket, files).await?;
        }
        let client = Client::on_the_server();
        let target = ("project", project.0);
        audit::record_in(&mut db, &client, Action::ProjectErased, None, target).await?;
    }
    db.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_addresses_come_from_the_name_and_end_in_random_characters() {
        for (name, start) in [
            ("Example site", "example-site-"),
            ("  Zoë & Söhne!  ", "zoe-sohne-"),
            ("李", "project-"),
            ("---", "project-"),
        ] {
            let first = slug(name).unwrap();
            assert!(first.starts_with(start), "{first}");
            assert_eq!(first.len(), start.len() + 4);
        }
        assert_ne!(slug("a").unwrap(), slug("a").unwrap());
        assert!(slug(&"long name ".repeat(8)).unwrap().len() <= 60);
    }
}
