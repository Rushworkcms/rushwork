// The next version, tried in a small repository of its own. `gh` is a stand-in that answers with LABELS.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, test } from "node:test";

const SCRIPT = join(import.meta.dirname, "next-version.sh");
let folder;

function run(program, args, more) {
  const env = {
    PATH: `${folder}/bin:${process.env.PATH}`,
    GH_REPO: "example/rushwork",
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_AUTHOR_NAME: "x",
    GIT_AUTHOR_EMAIL: "x@example.com",
    GIT_COMMITTER_NAME: "x",
    GIT_COMMITTER_EMAIL: "x@example.com",
    ...more,
  };
  return execFileSync(program, args, { cwd: `${folder}/repo`, env, encoding: "utf8", stdio: "pipe" }).trim();
}

function commit(...files) {
  for (const file of files) {
    mkdirSync(dirname(`${folder}/repo/${file}`), { recursive: true });
    writeFileSync(`${folder}/repo/${file}`, String(Math.random()));
  }
  run("git", ["add", "--all"]);
  run("git", ["commit", "--quiet", "--message", "x"]);
}

const tag = (name) => run("git", ["tag", name]);
const next = (...labels) => run(SCRIPT, [], { LABELS: labels.join("\n") });

beforeEach(() => {
  folder = mkdtempSync(join(tmpdir(), "version-"));
  mkdirSync(`${folder}/repo`);
  mkdirSync(`${folder}/bin`);
  writeFileSync(`${folder}/bin/gh`, '#!/bin/sh\n[ "$LABELS" = broken ] && exit 1\nprintf "%s\\n" "$LABELS"\n');
  chmodSync(`${folder}/bin/gh`, 0o755);
  run("git", ["init", "--quiet"]);
  commit("src/page.jsx", "backend/migrations/0001_first.sql");
});

afterEach(() => rmSync(folder, { recursive: true }));

test("the first version is 0.1.0", () => {
  tag("something-else");
  tag("v1.0.0-beta.1");
  assert.equal(next(), "0.1.0");
});

test("a change to what people run raises the third number", () => {
  tag("v0.9.9");
  tag("v0.10.9");
  for (const file of [
    "src/page.jsx",
    "backend/src/main.rs",
    "content/docs/index.mdx",
    "docker/server/Dockerfile",
    ".npmrc",
  ]) {
    commit(file);
    assert.equal(next("bug", "major"), "0.10.10", file);
    run("git", ["reset", "--quiet", "--hard", "HEAD~1"]);
  }
});

test("tests, workflows and the README need no release", () => {
  tag("v0.1.0");
  commit(".github/workflows/ci.yml", ".gitignore", "README.md", "e2e/types.spec.js", "backend/tests/types.rs");
  commit(
    "docker/caddy/attacks.test.mjs",
    "scripts/next-version.sh",
    "scripts/check-docs.mjs",
    ".agents/skills/a/SKILL.md",
  );
  assert.equal(next(), "");
  // They wait for the next change that does.
  commit("src/page.jsx");
  commit("README.md");
  assert.equal(next(), "0.1.1");
});

test("a new migration raises the second number", () => {
  tag("v1.2.3");
  commit("backend/migrations/0002_second.sql");
  commit("src/page.jsx");
  assert.equal(next(), "1.3.0");
});

test("a label asks for a greater step", () => {
  tag("v1.2.3");
  commit("README.md");
  assert.equal(next("release: minor"), "1.3.0");
  assert.equal(next("release: minor", "release: major"), "2.0.0");
  commit("backend/migrations/0002_second.sql");
  assert.equal(next("release: major"), "2.0.0");
});

test("nothing is guessed when GitHub does not answer", () => {
  tag("v1.2.3");
  commit("src/page.jsx");
  assert.throws(() => next("broken"));
});

test("an older commit never gets a version that is out", () => {
  tag("v0.1.0");
  commit("src/page.jsx");
  commit("src/page.jsx");
  tag("v0.1.1");
  assert.equal(next(), "");
  run("git", ["checkout", "--quiet", "HEAD~1"]);
  assert.throws(next, /already/);
});
