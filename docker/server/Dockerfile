# The folder to build from is backend/.
FROM rust:1.99.1-slim-trixie@sha256:f6c4a35d21dbb3c89d7a8d056c193e94fc09037f2b58dd858b09c39a47dd02d7 AS build
WORKDIR /build
COPY . .
# Docker keeps the packages between builds. The server itself is always compiled again: Cargo goes by file dates,
# and an older version of the source would otherwise get the program of a newer one.
RUN --mount=type=cache,id=rushwork-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=rushwork-target,target=/build/target,sharing=locked \
    find src -type f -exec touch {} + && cargo build --locked --release && cp target/release/rushwork /rushwork

FROM debian:trixie-20261218-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
# Without these, the check for leaked passwords cannot open HTTPS.
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=build /rushwork /usr/local/bin/
USER 1000:1000
ENTRYPOINT ["rushwork"]
CMD ["serve"]
