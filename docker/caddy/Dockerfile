FROM caddy:2.11.9-alpine@sha256:003a97808e781aa9f7e75cc2f43d34d461099031faf5e20faefb9f61126836f0
COPY Caddyfile /etc/caddy/Caddyfile
# The base image is only made again with a new version of Caddy. This adds the security fixes of the system since then.
RUN apk upgrade --no-cache
# A new volume takes over the owner of its folder. Caddy keeps the certificates there.
RUN chown 1000:1000 /data
USER 1000:1000
