# The folder to build from is the root of the project.
FROM node:26.15.1-trixie-slim@sha256:a74d637856659a6f5bb7e8e815a0c9c0be1901711ae0d0279c1e8a53e8d0c27e AS build
ENV NEXT_TELEMETRY_DISABLED=1
WORKDIR /studio
COPY package.json package-lock.json .npmrc ./
RUN npm ci
COPY . .
RUN npm run build && npm prune --omit=dev

FROM node:26.15.1-trixie-slim@sha256:a74d637856659a6f5bb7e8e815a0c9c0be1901711ae0d0279c1e8a53e8d0c27e
ENV NODE_ENV=production NEXT_TELEMETRY_DISABLED=1
WORKDIR /studio
# The finished Studio only needs Node itself. The other tools would bring their own packages, and their flaws.
RUN rm -rf /usr/local/lib/node_modules /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack /usr/local/bin/yarn* /opt/yarn*
COPY --from=build /studio ./
USER 1000:1000
CMD ["node_modules/.bin/next", "start", "--hostname", "0.0.0.0"]
