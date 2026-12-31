// Attacks a real Caddy that runs the real Caddyfile. Behind it, small servers stand in for Rust, the Studio and the file store.
// Run with: npm run test:caddy. The program is `caddy`, or the one named in CADDY.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import http2 from "node:http2";
import net from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import tls from "node:tls";

const HOST = "cms.example.com";
const MEDIA = "media.cms.example.com";
let caddy, folder, http, https, rust, slow, storage, studio, upload;
let log = "";

/** Answers with what arrived, so a test sees what Caddy really passed on. */
async function standIn(name) {
  const requests = [];
  // Accepts more than Caddy does, so a refusal can only come from Caddy.
  const server = createServer({ maxHeaderSize: 200_000 }, async (request, response) => {
    let size = 0;
    try {
      for await (const part of request) size += part.length;
    } catch {
      return;
    }
    const { method, url, headers } = request;
    requests.push({ method, url });
    response.setHeader("content-type", "application/json");
    response.end(JSON.stringify({ name, method, url, headers, size }));
  });
  server.keepAliveTimeout = 10_000;
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return { server, requests, address: `127.0.0.1:${server.address().port}` };
}

async function freePort() {
  const server = net.createServer().listen(0, "127.0.0.1");
  await once(server, "listening");
  const { port } = server.address();
  server.close();
  await once(server, "close");
  return port;
}

/** Sends exactly this text. Resolves with everything that came back once Caddy closes the connection. */
function send(text, { plain = false, servername = HOST, wait = 5000 } = {}) {
  return new Promise((resolve) => {
    const started = Date.now();
    let answer = "";
    const socket = plain
      ? net.connect(http, "127.0.0.1")
      : tls.connect({ port: https, host: "127.0.0.1", servername, rejectUnauthorized: false });
    const finish = (error) => {
      clearTimeout(timer);
      socket.destroy();
      const [head, ...body] = answer.split("\r\n\r\n");
      resolve({
        status: Number(answer.split(" ")[1] ?? 0),
        head,
        body: body.join(""),
        error,
        ms: Date.now() - started,
      });
    };
    const timer = setTimeout(finish, wait, new Error("Caddy kept the connection"));
    socket.on(plain ? "connect" : "secureConnect", () => socket.write(text));
    socket.on("data", (part) => (answer += part));
    socket.on("error", finish);
    socket.on("close", () => finish());
  });
}

const get = (path, headers = "") => `GET ${path} HTTP/1.1\r\nHost: ${HOST}\r\nConnection: close\r\n${headers}\r\n`;
const seen = ({ body }) => JSON.parse(body.slice(body.indexOf("{"), body.lastIndexOf("}") + 1));

/** A file on a slow connection: 2 KB in a second, for longer than any page may take. */
const slowUpload = () =>
  new Promise((resolve) => {
    const socket = tls.connect({ port: https, host: "127.0.0.1", servername: MEDIA, rejectUnauthorized: false });
    let answer = "";
    socket.on("secureConnect", () => {
      socket.write(
        `PUT /rushwork-uploads/slow HTTP/1.1\r\nHost: ${MEDIA}\r\nConnection: close\r\nContent-Length: ${36 * 2048}\r\n\r\n`,
      );
      let parts = 0;
      const timer = setInterval(() => {
        socket.write("a".repeat(2048));
        if (++parts === 36) clearInterval(timer);
      }, 1000);
      socket.on("close", () => clearInterval(timer));
    });
    socket.on("data", (part) => (answer += part));
    socket.on("error", () => {});
    socket.on("close", () => resolve(answer));
  });

/** Takes 30 seconds, so it starts first and runs beside the other tests. */
const slowClients = () =>
  Promise.all([
    send(`GET / HTTP/1.1\r\nHost: ${HOST}\r\nX-Slow: `, { wait: 15_000 }),
    send(`POST /api/v1/auth/login HTTP/1.1\r\nHost: ${HOST}\r\nContent-Length: 100\r\n\r\nslow`, { wait: 40_000 }),
    send(`PUT /rushwork-uploads/a HTTP/1.1\r\nHost: ${MEDIA}\r\nContent-Length: 100\r\n\r\nslow`, {
      servername: MEDIA,
      wait: 40_000,
    }),
  ]);

before(async () => {
  folder = await mkdtemp(join(tmpdir(), "caddy-"));
  [rust, studio, storage] = [await standIn("rust"), await standIn("studio"), await standIn("storage")];
  [http, https] = [await freePort(), await freePort()];
  // Only what a test cannot have changes: the ports, a public certificate, and the names of the two servers.
  const changes = [
    [
      "admin unix//run/caddy/admin.sock",
      `admin off\n\tlocal_certs\n\tskip_install_trust\n\thttp_port ${http}\n\thttps_port ${https}`,
    ],
    ["server:8000", rust.address],
    ["studio:3000", studio.address],
    ["storage:8333", storage.address],
  ];
  let config = await readFile(new URL("Caddyfile", import.meta.url), "utf8");
  for (const [from, to] of changes) {
    assert.ok(config.includes(from), `${from} must be in the Caddyfile`);
    config = config.replaceAll(from, to);
  }
  await writeFile(join(folder, "Caddyfile"), config);
  caddy = spawn(
    process.env.CADDY ?? "caddy",
    ["run", "--config", join(folder, "Caddyfile"), "--adapter", "caddyfile"],
    {
      env: { PATH: process.env.PATH, HOME: folder, XDG_DATA_HOME: folder, RUSHWORK_DOMAIN: HOST, MEDIA_DOMAIN: MEDIA },
      stdio: ["ignore", "ignore", "pipe"],
    },
  );
  caddy.stderr.on("data", (part) => (log += part));
  for (let tries = 0; tries < 100; tries++) {
    if (caddy.exitCode !== null) break;
    if ((await send(get("/"), { wait: 1000 })).status === 200) {
      slow = slowClients();
      upload = slowUpload();
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error(`Caddy did not start:\n${log}`);
});

after(async () => {
  if (caddy?.exitCode === null) {
    caddy.kill();
    await once(caddy, "exit");
  }
  rust?.server.close();
  studio?.server.close();
  storage?.server.close();
  if (folder) await rm(folder, { recursive: true });
});

test("each address goes to its own program", async () => {
  for (const [path, name] of [
    ["/", "studio"],
    ["/status", "studio"],
    ["/api/v1/auth/session", "rust"],
    ["/delivery/articles", "rust"],
    ["/health/ready", "studio"],
    ["/api/v1", "studio"],
  ]) {
    assert.equal(seen(await send(get(path))).name, name, path);
  }
});

test("forged_client_address_is_ignored", async () => {
  const forged = [
    "X-Forwarded-For: 1.1.1.1",
    "X-Forwarded-For: 2.2.2.2",
    "X-Forwarded-Host: evil.example.net",
    "X-Forwarded-Proto: http",
  ];
  const { headers } = seen(await send(get("/api/v1/setup", forged.join("\r\n") + "\r\n")));
  assert.equal(headers["x-forwarded-for"], "127.0.0.1");
  assert.equal(headers["x-forwarded-host"], HOST);
  assert.equal(headers["x-forwarded-proto"], "https");
});

test("escaped_paths_get_no_extra_rights", async () => {
  // Health is for the inside only, so no spelling may carry it to Rust under its real name.
  for (const path of [
    "/health/ready",
    "/api/v1/../../health/ready",
    "/api/v1/%2e%2e/%2e%2e/health/ready",
    "/api/v1/..%2f..%2fhealth/ready",
    "//health/ready",
    "/api/v1/%2e%2e%2f%2e%2e%2fhealth%2fready",
  ]) {
    rust.requests.length = 0;
    await send(get(path));
    assert.ok(!rust.requests.some(({ url }) => url === "/health/ready"), path);
  }
  // An escaped slash stays escaped, so it cannot become a part of the path on the way.
  assert.equal(seen(await send(get("/api/v1/auth/sessions/a%2Fb"))).url, "/api/v1/auth/sessions/a%2Fb");
});

test("two_lengths_are_refused", async () => {
  const start = `POST /api/v1/auth/login HTTP/1.1\r\nHost: ${HOST}\r\n`;
  const hidden = "GET /api/v1/hidden HTTP/1.1\r\nHost: x\r\n\r\n";
  for (const lengths of [
    `Content-Length: 4\r\nContent-Length: ${hidden.length}\r\n\r\n${hidden}`,
    `Content-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n${hidden}`,
    `Transfer-Encoding: chunked, identity\r\n\r\n0\r\n\r\n${hidden}`,
    `Transfer-Encoding : chunked\r\n\r\n0\r\n\r\n${hidden}`,
  ]) {
    rust.requests.length = 0;
    const { status } = await send(start + lengths, { wait: 1500 });
    const passed = rust.requests.filter(({ url }) => url === "/api/v1/hidden");
    assert.deepEqual(passed, [], lengths);
    assert.ok(status >= 400 || rust.requests.length === 1, `${status} ${lengths}`);
  }
});

test("a body that is too large never arrives whole", async () => {
  const post = (size) =>
    `POST /api/v1/auth/login HTTP/1.1\r\nHost: ${HOST}\r\nConnection: close\r\nContent-Length: ${size}\r\n\r\n${"a".repeat(size)}`;
  assert.equal(seen(await send(post(64 * 1024))).size, 64 * 1024);
  rust.requests.length = 0;
  assert.equal((await send(post(80_000))).status, 413);
  const chunk = `POST /api/v1/auth/login HTTP/1.1\r\nHost: ${HOST}\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n13880\r\n${"a".repeat(80_000)}\r\n0\r\n\r\n`;
  assert.ok((await send(chunk)).status >= 400);
  assert.deepEqual(rust.requests, []);
});

test("only documents and drafts of types may be larger", async () => {
  const post = (path, size) =>
    `POST ${path} HTTP/1.1\r\nHost: ${HOST}\r\nConnection: close\r\nContent-Length: ${size}\r\n\r\n${"a".repeat(size)}`;
  const project = "/api/v1/projects/example-ab12";
  for (const path of [`${project}/entries`, `${project}/entries/a1/document`]) {
    assert.equal(seen(await send(post(path, 512 * 1024))).size, 512 * 1024, path);
    assert.equal((await send(post(path, 600_000))).status, 413, path);
  }
  const draft = `${project}/types/a1/draft`;
  assert.equal(seen(await send(post(draft, 256 * 1024))).size, 256 * 1024);
  assert.equal((await send(post(draft, 300_000))).status, 413);
  for (const path of [`${project}/types`, `${draft}/check`, `${project}/types/a1/publish`])
    assert.equal((await send(post(path, 80_000))).status, 413, path);
});

test("the hostname for files gives files and takes uploads, and nothing else", async () => {
  const ask = (method, path, more = "") =>
    send(`${method} ${path} HTTP/1.1\r\nHost: ${MEDIA}\r\nConnection: close\r\n${more}\r\n`, { servername: MEDIA });
  const file = await ask("GET", "/rushwork-media/a/b.jpg?response-content-type=text/html&acl");
  assert.equal(seen(file).url, "/rushwork-media/a/b.jpg");
  assert.match(file.head, /^x-content-type-options: nosniff\r?$/im);
  assert.match(file.head, /^content-security-policy: default-src 'none'.*sandbox\r?$/im);
  const signed = "/rushwork-uploads/a?X-Amz-Signature=b";
  assert.equal(seen(await ask("PUT", signed, "Content-Length: 0\r\n")).url, signed);
  assert.equal(seen(await ask("PUT", signed, "Content-Length: 0\r\n")).headers.host, MEDIA);
  // The signature covers the whole query, so all of it has to arrive.
  const hidden =
    "/rushwork-private/a/b.jpg?X-Amz-Credential=c&X-Amz-Expires=1800&X-Amz-Signature=b&response-content-disposition=attachment";
  const shown = await ask("GET", hidden);
  assert.equal(seen(shown).url, hidden);
  assert.match(shown.head, /^cache-control: private, max-age=1800\r?$/im);
  assert.match(shown.head, /^content-security-policy: default-src 'none'.*sandbox\r?$/im);
  // Saving a public file under its name works the same way. Half a signature is none, and the store would ignore it.
  const saved =
    "/rushwork-media/a/b.jpg?X-Amz-Credential=c&X-Amz-Signature=b&response-content-disposition=attachment%3B%20filename%3D%22a.jpg%22";
  const download = await ask("GET", saved);
  assert.equal(seen(download).url, saved);
  assert.match(download.head, /^cache-control: private, max-age=1800\r?$/im);
  for (const half of ["X-Amz-Signature=b", "X-Amz-Credential=c"]) {
    const answer = await ask("GET", `/rushwork-media/a/b.jpg?${half}&response-content-type=text/html`);
    assert.equal(seen(answer).url, "/rushwork-media/a/b.jpg");
  }

  storage.requests.length = 0;
  for (const [method, path] of [
    ["GET", signed],
    ["DELETE", "/rushwork-media/a/b.jpg"],
    ["PUT", "/rushwork-media/a/b.jpg"],
    ["GET", "/"],
    ["GET", "/rushwork-media"],
    ["GET", "/rushwork-media/"],
    ["GET", "/rushwork-media/a/"],
    ["GET", "/rushwork-media/a/%2f"],
    ["HEAD", "/rushwork-media/a/?list-type=2"],
    ["GET", "/api/v1/setup"],
    ["GET", "/rushwork-media/../rushwork-uploads/a"],
    ["GET", "/rushwork-media/%2e%2e/rushwork-uploads/a"],
    ["GET", "/rushwork-private/a/b.jpg"],
    ["GET", "/rushwork-private/a/b.jpg?x-amz-signature=b"],
    ["GET", "/rushwork-private/a/b.jpg?X-Amz-Signature=b"],
    ["GET", "/rushwork-media/?list-type=2&X-Amz-Credential=c&X-Amz-Signature=b"],
    ["GET", "/rushwork-private/?list-type=2&X-Amz-Credential=c&X-Amz-Signature=b"],
    ["GET", "/rushwork-private?list-type=2&X-Amz-Credential=c&X-Amz-Signature=b"],
    ["PUT", "/rushwork-private/a/b.jpg?X-Amz-Credential=c&X-Amz-Signature=b"],
    ["DELETE", "/rushwork-private/a/b.jpg?X-Amz-Credential=c&X-Amz-Signature=b"],
    ["GET", "/rushwork-media/../rushwork-private/a/b.jpg"],
    ["GET", "/rushwork-media/%2e%2e/rushwork-private/a/b.jpg"],
  ]) {
    await ask(method, path);
    const other = storage.requests.filter(
      ({ url }) => !url.startsWith("/rushwork-media/") || /uploads|private|(\/|%2f)$/i.test(url),
    );
    assert.deepEqual(other, [], `${method} ${path}`);
  }
  assert.ok(!storage.requests.some(({ method }) => method !== "GET"));
});

test("large headers are refused", async () => {
  studio.requests.length = 0;
  assert.equal((await send(get("/", `X-Large: ${"a".repeat(40_000)}\r\n`))).status, 431);
  assert.deepEqual(studio.requests, []);
});

test("another hostname gets no certificate and no page", async () => {
  const other = await send("GET / HTTP/1.1\r\nHost: evil.example.net\r\n\r\n", { servername: "evil.example.net" });
  assert.ok(other.error && !other.status);
  const hidden = await send("GET / HTTP/1.1\r\nHost: evil.example.net\r\nConnection: close\r\n\r\n");
  assert.equal(hidden.status, 421);
  const plain = await send("GET / HTTP/1.1\r\nHost: evil.example.net\r\n\r\n", { plain: true });
  assert.equal(plain.status, 0);
});

test("without HTTPS only pages are sent on, never the API", async () => {
  const page = await send(get("/sign-in?next=%2Fstatus"), { plain: true });
  assert.equal(page.status, 308);
  assert.match(page.head, /^location: https:\/\/cms\.example\.com\/sign-in\?next=%2Fstatus\r?$/im);
  rust.requests.length = 0;
  assert.equal((await send(get("/api/v1/auth/session"), { plain: true })).status, 0);
  assert.deepEqual(rust.requests, []);
});

test("every answer over HTTPS asks for HTTPS only", async () => {
  for (const request of [get("/"), get("/api/v1/setup"), get("/", `Content-Length: 80000\r\n`)]) {
    const { head } = await send(request);
    assert.equal(head.match(/^strict-transport-security: max-age=63072000\r?$/gim)?.length, 1, head);
  }
});

test("HTTP/2 works, old TLS and HTTP/3 do not", async () => {
  const client = http2.connect(`https://127.0.0.1:${https}`, { servername: HOST, rejectUnauthorized: false });
  const request = client.request({ ":path": "/api/v1/setup", ":authority": HOST });
  const [headers] = await once(request, "response");
  assert.equal(headers[":status"], 200);
  assert.equal(headers["alt-svc"], undefined);
  client.close();
  const old = tls.connect({
    port: https,
    host: "127.0.0.1",
    servername: HOST,
    maxVersion: "TLSv1.1",
    minVersion: "TLSv1",
    ciphers: "DEFAULT@SECLEVEL=0",
    rejectUnauthorized: false,
  });
  const [error] = await once(old, "error");
  assert.match(error.message, /protocol version|unsupported protocol/i);
});

test("slow_client_is_cut_off", async () => {
  const [headers, body, file] = await slow;
  assert.ok(!headers.error && headers.ms < 12_000, `headers: ${headers.ms} ms`);
  assert.ok(!body.error && body.ms < 34_000, `body: ${body.ms} ms`);
  assert.ok(!file.error && file.ms < 34_000, `file: ${file.ms} ms`);
});

test("a large file may take longer than a page", async () => {
  assert.match(await upload, /^HTTP\/1\.1 200 /);
});

test("Caddy closes an unused connection before the server does", async () => {
  const open = () => new Promise((resolve) => rust.server.getConnections((_, count) => resolve(count)));
  await send(get("/api/v1/setup"));
  assert.ok((await open()) > 0);
  await new Promise((resolve) => setTimeout(resolve, 6000));
  assert.equal(await open(), 0);
});

test("a server that restarts loses nothing, and the log holds no address", async () => {
  const [host, port] = rust.address.split(":");
  rust.server.close();
  rust.server.closeAllConnections();
  const waiting = send(get("/api/v1/setup?code=marked-secret", "Cookie: a=marked-secret\r\n"), { wait: 8000 });
  await new Promise((resolve) => setTimeout(resolve, 1000));
  rust.server.listen(Number(port), host);
  assert.equal((await waiting).status, 200);

  rust.server.close();
  rust.server.closeAllConnections();
  const gone = await send(get("/api/v1/setup?code=marked-secret", "Cookie: a=marked-secret\r\n"), { wait: 8000 });
  assert.equal(gone.status, 502);
  assert.match(gone.head, /strict-transport-security/i);
  rust.server.listen(Number(port), host);
  assert.match(log, /connection refused/);
  assert.doesNotMatch(log, /marked-secret/);
});
