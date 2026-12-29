#!/bin/sh
# Writes new random keys and passwords. Never replaces an existing file.
# Without a hostname: backend/.env for this computer. With one: backend/.env.production for a server.
set -eu
umask 077
domain="${1:-}"
name="backend/.env${domain:+.production}"
file="$(dirname "$0")/../$name"

# The first test also stops a line break, which would add a setting.
if [ -n "$domain" ] && { [ -n "$(printf '%s' "$domain" | LC_ALL=C tr -d 'a-z0-9.-' | od -An -c)" ] || ! printf '%s\n' "$domain" | grep -qxE '([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z][a-z0-9-]*[a-z0-9]'; }; then
  echo "Write only the hostname in small letters, like cms.example.com. Nothing was changed." >&2
  exit 1
fi
if [ -e "$file" ]; then
  echo "$name already exists. Nothing was changed." >&2
  exit 1
fi

key() { openssl rand -base64 32; }
password() { openssl rand -hex 24; }
owner=$(password) app=$(password) delivery=$(password) redis=$(password)

secrets() {
  cat <<EOF
# Back up the first two, away from the database. Losing the first locks out every password.
# Losing the second stops every authenticator app.
RUSHWORK_PASSWORD_KEY=$(key)
RUSHWORK_TWO_STEP_KEY=$(key)
RUSHWORK_SIGNING_KEY=$(key)

POSTGRES_PASSWORD=$(password)
RUSHWORK_OWNER_PASSWORD=$owner
RUSHWORK_APP_PASSWORD=$app
RUSHWORK_DELIVERY_PASSWORD=$delivery
REDIS_PASSWORD=$redis
STORAGE_KEY_ID=$(openssl rand -hex 10)
STORAGE_SECRET_KEY=$(password)
EOF
}

if [ -n "$domain" ]; then
  cat > "$file" <<EOF
RUSHWORK_DOMAIN=$domain
# Uploaded files get their own hostname. It needs a DNS record like the one above.
MEDIA_DOMAIN=media.$domain

# Fill in both. Keep the single quotes, or a $ in your password is read as a setting.
# Use smtps://user:password@mail.example.com or smtp://user:password@mail.example.com:587?tls=required
SMTP_URL=''
MAIL_FROM=''

$(secrets)
EOF
  echo "Wrote $name. Only you can read it. Next, fill in SMTP_URL and MAIL_FROM there."
  exit
fi

cat > "$file" <<EOF
RUSHWORK_PUBLIC_URL=http://localhost:3000
RUSHWORK_LISTEN=127.0.0.1:8000

DATABASE_URL=postgres://rushwork_app:$app@127.0.0.1:5432/rushwork
DATABASE_DELIVERY_URL=postgres://rushwork_delivery:$delivery@127.0.0.1:5432/rushwork
DATABASE_MIGRATION_URL=postgres://rushwork_owner:$owner@127.0.0.1:5432/rushwork
REDIS_URL=redis://:$redis@127.0.0.1:6379

# Emails go to the mail catcher of docker-compose.yml: http://127.0.0.1:8025
SMTP_URL=smtp://127.0.0.1:1025
MAIL_FROM="Rushwork <cms@example.com>"

# The file store of docker-compose.yml. Prepare it once with: npm run storage
STORAGE_URL=http://127.0.0.1:8333
MEDIA_URL=http://127.0.0.1:8333/rushwork-media

$(secrets)
EOF
echo "Wrote $name. Only you can read it. More settings are explained in backend/.env.example."
