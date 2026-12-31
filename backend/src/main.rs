use std::sync::Arc;

use anyhow::{Context, bail};
use rushwork::modules::auth::application::devices;
use rushwork::{
    App, config, database, error::Error, middleware::client::Client, modules, outgoing::Resolvers,
    routes, server, storage::Storage, workers::Worker,
};
use tokio::{net::TcpListener, sync::oneshot};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "Usage: rushwork <command>

  serve        Start the API
  worker       Send emails, check uploaded files, look for DNS records and erase what was deleted
  migrate      Bring the database up to date
  storage      Create the three buckets of the storage, and the rules for uploads and for reading
  probe        Look into videos and sounds for the worker. Runs alone, without a secret
  setup-code   Print a new code for creating the first owner
  reset-two-step <email>
               Remove the authenticator app and recovery codes of someone who lost both
  sign-out <email>
               End every session of one account
  suspend-account <email>
               Close one account until open-account
  open-account <email>
  openapi      Print the API description";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let command = std::env::args().nth(1).unwrap_or_default();
    if command == "openapi" {
        return print(&routes::openapi()?);
    }

    // A missing .env is normal in production, a broken one is a mistake to report.
    match dotenvy::dotenv() {
        Err(error) if !error.not_found() => {
            return Err(error).context("The .env file is not valid");
        }
        _ => {}
    }
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_from_env("RUSHWORK_LOG").unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    match command.as_str() {
        "serve" => serve().await,
        "worker" => work().await,
        "storage" => prepare_storage().await,
        "probe" => probe().await,
        "setup-code" => setup_code().await,
        "reset-two-step" => reset_two_step().await,
        "sign-out" => sign_out().await,
        "suspend-account" => set_open(false).await,
        "open-account" => set_open(true).await,
        "migrate" => {
            database::migrate(&config::migration_url()?).await?;
            tracing::info!("The database is up to date");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

async fn serve() -> anyhow::Result<()> {
    let settings = config::Settings::from_env()?;
    let pool = database::connect(&settings.database_url).await?;
    let delivery = database::connect_delivery(&settings.delivery_url).await?;
    let redis = match &settings.redis_url {
        Some(url) => Some(database::connect_redis(url)?),
        None => None,
    };
    let (listen, public_url) = (settings.listen, settings.public_url.clone());
    let app = App::new(settings, pool, delivery, redis)?;
    let (requests, pool) = (app.requests.clone(), app.database.clone());
    let listener = TcpListener::bind(listen)
        .await
        .with_context(|| format!("Cannot listen on {listen}"))?;

    tracing::info!(address = %listen, %public_url, "Rushwork is ready");
    let (answered, end) = oneshot::channel();
    let answering = server::run(
        listener,
        routes::router(app),
        server::Limits::default(),
        stop_signal(),
    );
    tokio::join!(
        async {
            answering.await;
            let _: Result<(), ()> = answered.send(());
        },
        requests.save_until(&pool, async {
            let _ = end.await;
        })
    );
    Ok(())
}

async fn work() -> anyhow::Result<()> {
    let settings = config::Settings::from_env()?;
    let mail = config::MailSettings::from_env()?;
    let pool = database::connect(&settings.database_url).await?;
    let dns = Arc::new(Resolvers::new(&settings.dns_resolvers)?);
    let worker = Worker::new(pool, settings, mail, dns)?;
    tracing::info!("The worker is ready");
    worker.run(stop_signal()).await;
    Ok(())
}

async fn prepare_storage() -> anyhow::Result<()> {
    let settings = config::Settings::from_env()?;
    let storage = settings
        .storage
        .context("STORAGE_URL is not set, so there is nothing to prepare")?;
    let storage = Storage::new(storage)?;
    let refused = storage.prepare(&settings.public_url).await?;
    let names = &storage.settings;
    if refused.contains(&"cors") {
        print(&format!(
            "The storage did not accept the rule for uploads. Set it by hand: {} may receive PUT from {}",
            names.uploads,
            settings.public_url.origin().ascii_serialization()
        ))?;
    }
    if refused.contains(&"policy") {
        print(&format!(
            "The storage did not accept the rule for reading. Set it by hand: everyone may read single files in {}, but not list them",
            names.media
        ))?;
    }
    if refused.contains(&"lifecycle") {
        print(&format!(
            "The storage did not accept the rule for old uploads. Set it by hand: files in {} are erased after 10 days, and unfinished uploads in parts after 2",
            names.uploads
        ))?;
    }
    if refused.is_empty() {
        print("The storage is ready.")?;
    }
    Ok(())
}

async fn probe() -> anyhow::Result<()> {
    let (listen, folder, most_bytes) = config::probe_service()?;
    modules::media::probe::serve(listen, folder, most_bytes, stop_signal()).await
}

async fn setup_code() -> anyhow::Result<()> {
    let settings = config::Settings::from_env()?;
    let pool = database::connect(&settings.database_url).await?;
    let code = modules::auth::domain::typed_code::setup()?;
    if !modules::installation::save_setup_code(
        &pool,
        modules::auth::domain::typed_code::hash(&code),
    )
    .await?
    {
        bail!("This installation already has its owner, so there is no setup code");
    }
    print(&format!(
        "Setup code: {code}\nType it within one hour at {}setup",
        settings.public_url
    ))
}

/// For commands about one account.
async fn email_and_database() -> anyhow::Result<(String, sqlx::PgPool)> {
    let email = std::env::args().nth(2).context(USAGE)?;
    let settings = config::Settings::from_env()?;
    Ok((email, database::connect(&settings.database_url).await?))
}

async fn sign_out() -> anyhow::Result<()> {
    let (email, pool) = email_and_database().await?;
    match devices::sign_out_on_server(&pool, &Client::on_the_server(), &email).await {
        Ok(()) => print("Every device of this account is signed out."),
        Err(Error::NotFound) => bail!("No account uses this address. Nothing changed"),
        Err(error) => Err(error.into()),
    }
}

async fn set_open(open: bool) -> anyhow::Result<()> {
    let (email, pool) = email_and_database().await?;
    match devices::set_open(&pool, &Client::on_the_server(), &email, open).await {
        Ok(true) if open => print("This account is open. The person can sign in again."),
        Ok(true) => print(
            "This account is suspended and signed out everywhere. Its projects and API keys stay as they are.",
        ),
        Ok(false) => bail!("The account already is that way. Nothing changed"),
        Err(Error::NotFound) => bail!("No account uses this address. Nothing changed"),
        Err(Error::Conflict(_, text)) => bail!("{text} Nothing changed"),
        Err(error) => Err(error.into()),
    }
}

async fn reset_two_step() -> anyhow::Result<()> {
    let (email, pool) = email_and_database().await?;
    let removed = modules::auth::application::two_step::reset_on_server(
        &pool,
        &Client::on_the_server(),
        &email,
    )
    .await;
    match removed {
        Ok(true) => print(
            "Two-step codes are removed, and every device of this account is signed out. Now only the password protects it.",
        ),
        Ok(false) => bail!("This account does not use two-step codes. Nothing changed"),
        Err(Error::NotFound) => bail!("No account uses this address. Nothing changed"),
        Err(error) => Err(error.into()),
    }
}

async fn stop_signal() {
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}

fn print(text: &str) -> anyhow::Result<()> {
    use std::io::Write;
    writeln!(std::io::stdout(), "{text}")?;
    Ok(())
}
