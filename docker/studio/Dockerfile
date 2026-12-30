# The folder to build from is the root of the project.
FROM node:24.24.0-trixie-slim@sha256:fc3d17e5f2086c620cceb5410af6a7b1e44e6e3079865fbd991101784c896fe6 AS build
ENV NEXT_TELEMETRY_DISABLED=1
WORKDIR /studio
COPY package.json package-lock.json .npmrc ./
RUN npm ci
COPY . .
RUN npm run build && npm prune --omit=dev

FROM node:24.24.0-trixie-slim@sha256:fc3d17e5f2086c620cceb5410af6a7b1e44e6e3079865fbd991101784c896fe6
ENV NODE_ENV=production NEXT_TELEMETRY_DISABLED=1
WORKDIR /studio
# The finished Studio only needs Node itself. The other tools would bring their own packages, and their flaws.
RUN rm -rf /usr/local/lib/node_modules /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack /usr/local/bin/yarn* /opt/yarn*
COPY --from=build /studio ./
USER 1000:1000
CMD ["node_modules/.bin/next", "start", "--hostname", "0.0.0.0"]
