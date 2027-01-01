# Rushwork

An open-source, self-hosted headless CMS. Rushwork manages your content: its structure, relations, versions and delivery. Your own website decides how it looks.

**Status: early development, version 0.1.** What works:

- **Projects** with members, roles, websites, environments and API keys. Projects cannot see each other.
- **Content** modelled from your own types, components and fields, in several languages, with every version kept.
- **Files** in your own storage, with pictures in several sizes.
- **Publishing** now or at a chosen time, with a review by a second person where you want one.
- **Delivery API** for your websites, and previews of drafts on your own website.
- **Webhooks and apps** that connect other programs.
- **Sign-in** with a password and two-step codes, a passkey, or an account at Google, Microsoft or GitHub.

The documentation is part of the Studio, at `/docs`. Its pages are in [`content/docs`](content/docs).

## Parts

| Part           | Where      | Made with                               |
| -------------- | ---------- | --------------------------------------- |
| Studio         | `src/`     | Next.js, Tailwind CSS, Radix Primitives |
| API and worker | `backend/` | Rust, Axum, SQLx                        |
| Data           | `docker/`  | PostgreSQL. Redis is optional           |
| Files          | `docker/`  | SeaweedFS, or any S3 service            |
| HTTPS          | `docker/`  | Caddy, in production only               |

The Rust server decides every permission. The Studio only shows screens.

## Start it on your computer

You need Node.js 22.12 or newer, Rust 1.95 or newer, Docker with Compose, and OpenSSL.

1. Install the packages and create `backend/.env` with new random keys:

   ```bash
   npm ci
   ./scripts/new-env.sh
   ```

2. Start PostgreSQL, Redis, the file store and the mail catcher, then set up the database and the buckets for files:

   ```bash
   npm run services
   npm run migrate
   npm run storage
   ```

3. Start the API, the email worker and the Studio, each in its own terminal:

   ```bash
   npm run api
   ```

   ```bash
   npm run worker
   ```

   ```bash
   npm run dev
   ```

4. Get a setup code, open <http://localhost:3000> and create the owner account. The owner needs two-step codes, so have an authenticator app ready:

   ```bash
   npm run setup-code
   ```

Use `localhost`, not `127.0.0.1`: the server answers only to the address in `RUSHWORK_PUBLIC_URL`.

Emails are not sent during development. Read them at <http://127.0.0.1:8025>.

## Put it on a server

You need a server with Docker and Compose, a hostname like `cms.example.com`, and a mail server that sends your emails.

1. Point the hostname, and the same one with `media.` in front, to the IPv4 address of the server with A records. Do not add AAAA records, because this setup answers on IPv4 only. Open the ports 80 and 443.

2. Write the settings with your hostname. Then fill in `SMTP_URL` and `MAIL_FROM` in `backend/.env.production`:

   ```bash
   ./scripts/new-env.sh cms.example.com
   ```

3. Build and start everything. Caddy gets the HTTPS certificates by itself:

   ```bash
   npm run production
   ```

4. Get a setup code, then open your hostname and create the owner account:

   ```bash
   docker compose --env-file backend/.env.production --file docker-compose.production.yml exec server rushwork setup-code
   ```

To download the images of a release instead of building them, see [With finished images](content/docs/run/updates.mdx#with-finished-images).

To update, get the new version of the code and repeat step 3. It also brings the database up to date.

Only Caddy can be reached from outside. The Studio, the server, PostgreSQL, Redis and the file store have no open ports. To try all of this on your own computer first, use the hostname `cms.localhost`. Your browser will warn about its certificate.

If you use your own proxy instead of Caddy, copy what [`docker/caddy/Caddyfile`](docker/caddy/Caddyfile) does. The `Strict-Transport-Security` header, the size limits and the time limits are set only there. Name your proxy in `TRUSTED_PROXIES`.

## Settings

Every setting is explained in [Configuration](content/docs/run/configuration.mdx) and [`backend/.env.example`](backend/.env.example). On a server they belong in `backend/.env.production`. Before real use, know this:

- **Back up `RUSHWORK_PASSWORD_KEY` and `RUSHWORK_TWO_STEP_KEY`, away from the database.** Losing the first one locks out every password. Losing the second one stops every authenticator app, and people need a recovery code to sign in.
- PostgreSQL must be 18.7 or newer. The server refuses older ones, because they have known holes in row security.
- Two-step codes depend on the time. Keep the clock of the server right.
- Only people with an invitation can join. To let anyone create an account, set `REGISTRATION_MODE=open`.
- People can also sign in with a passkey, and with Google, Microsoft or GitHub once you [set those up](content/docs/run/sign-in-providers.mdx).
- `TWO_STEP_CODES=everyone` asks every account for a second step, not only the people who can let others in.
- The server asks `1.1.1.1` and `9.9.9.9` for the DNS records of websites. Choose others with `DNS_RESOLVERS`.

## When someone loses their phone

A recovery code signs them in, and then they can replace the app. If the codes are gone too, make sure it is really them, then run this on the server:

```bash
cd backend && cargo run -- reset-two-step name@example.com
```

With the production setup, run it inside the container instead:

```bash
docker compose --env-file backend/.env.production --file docker-compose.production.yml exec server rushwork reset-two-step name@example.com
```

Their password stays, their devices are signed out, and they get an email about it. The owner sets up a new app at the next sign-in.

`sign-out`, `suspend-account` and `open-account` work the same way. [Help people with their accounts](content/docs/run/accounts.mdx) explains them.

## Check your changes

```bash
npm run lint && npm run test:docs && npm run build && npm run test:e2e
```

```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

The account and attack tests need a real PostgreSQL. They create their own databases, so they ask for an administrator:

```bash
cd backend && set -a && . ./.env && export DATABASE_ADMIN_URL="postgres://postgres:$POSTGRES_PASSWORD@127.0.0.1:5432/postgres" && cargo test -- --include-ignored
```

The attack tests for Caddy need the `caddy` program, or its path in `CADDY`:

```bash
npm run test:caddy
```

If you change an API address, write its description again with `cd backend && cargo run -- openapi > ../content/openapi.json`.

GitHub runs all of this for every pull request, after every merge, and once a week. The workflows are in [`.github/workflows`](.github/workflows). `All tests` is the one result to require before a merge.

## Releases

Every merge into `main` that changes what people run becomes a release by itself. GitHub runs every test, picks the version, builds the images for Intel, AMD and ARM servers, publishes them and writes the release with its tag. If one test fails, nothing is published.

| What was merged                                  | Next version after 1.2.3 |
| ------------------------------------------------ | ------------------------ |
| Only tests, workflows, the README or other notes | None                     |
| Anything else                                    | 1.2.4                    |
| A new file in `backend/migrations`               | 1.3.0                    |
| A pull request with the label `release: minor`   | 1.3.0                    |
| A pull request with the label `release: major`   | 2.0.0                    |

Put a label on the pull request before you merge it. [`scripts/next-version.sh`](scripts/next-version.sh) has the exact rules, and `npm run test:version` tests them.

Nobody writes a version into a file. The repository always says `0.0.0`, and the release puts the right one into the images.

If a release stops halfway, open the newest run of **Release** under **Actions** and choose **Re-run failed jobs**. To approve each release before it is published, add people under **Settings**, **Environments**, **release**.

## License

Rushwork is free software under the [GNU Affero General Public License, version 3](LICENSE) (`AGPL-3.0-only`). You may use, change and share it. If you let other people use a changed version over a network, offer them its source code too.

The skills in `.agents/skills` come from other projects and keep their own licenses.
