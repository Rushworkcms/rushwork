# The folder to build from is backend/.
FROM rust:1.100.1-slim-trixie@sha256:ad7ede69a91f2774ba938f9beeb7971568f056854f269b7be7b27cfb4d72062e AS build
WORKDIR /build
COPY . .
# Docker keeps the packages between builds. The server itself is always compiled again: Cargo goes by file dates,
# and an older version of the source would otherwise get the program of a newer one.
RUN --mount=type=cache,id=rushwork-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=rushwork-target,target=/build/target,sharing=locked \
    find src -type f -exec touch {} + && cargo build --locked --release && cp target/release/rushwork /rushwork

FROM debian:trixie-20261218-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979 AS debian

# `rushwork probe` with FFmpeg. It opens videos from strangers, so it is an image of its own and gets no secret.
FROM debian AS probe
RUN apt-get update && apt-get install --yes --no-install-recommends ffmpeg && rm -rf /var/lib/apt/lists/* \
    && install --directory --owner=1000 --group=1000 --mode=0700 /work
COPY --from=build /rushwork /usr/local/bin/
USER 1000:1000
ENV RUSHWORK_LISTEN=0.0.0.0:8090 PROBE_FOLDER=/work
ENTRYPOINT ["rushwork"]
CMD ["probe"]

FROM debian AS server
# Without these, the check for leaked passwords cannot open HTTPS.
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=build /rushwork /usr/local/bin/
USER 1000:1000
ENTRYPOINT ["rushwork"]
CMD ["serve"]
