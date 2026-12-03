const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test } = require("node:test");
const { createServer } = require("../server");

const login = { username: "hannes", password: "secret-password" };

async function start() {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "easyalias-sync-"));
  const instance = createServer({ ...login, dataDir });
  await new Promise((resolve) => instance.server.listen(0, "127.0.0.1", resolve));
  const base = `http://127.0.0.1:${instance.server.address().port}`;
  const call = async (pathname, body, token) => {
    const response = await fetch(base + pathname, {
      method: body === undefined ? "GET" : "POST",
      headers: { "Content-Type": "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
      body: body === undefined ? undefined : JSON.stringify(body)
    });
    return { status: response.status, body: await response.json().catch(() => ({})) };
  };
  const signIn = async (device) => (await call("/api/login", { ...login, device })).body.token;
  const stop = () => {
    for (const listener of instance.store.listeners) listener.response.end();
    instance.server.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  };
  return { ...instance, call, signIn, stop };
}

const iso = (offsetMs = 0) => new Date(Date.now() + offsetMs).toISOString();
const alias = (id, name, command, updatedAt, scope) => ({
  kind: "alias", id, updatedAt, deleted: false, scope,
  data: { id, name, path: "", action: "custom", customCommand: command, commandPreview: command, favorite: false, createdAt: updatedAt, updatedAt, global: true }
});
const sync = (s, token, platform, changes = [], since = 0) =>
  s.call("/api/sync", { platform, since, clientTime: iso(), changes }, token).then((result) => result.body);

test("entries for all devices reach every operating system, the others stay put", async () => {
  const s = await start();
  try {
    const mac = await s.signIn("Mac");
    const windows = await s.signIn("Windows PC");
    const linux = await s.signIn("Linux PC");
    await sync(s, mac, "macos", [alias("a1", "gs", "git status", iso(-1000), "shared"), alias("a2", "ll", "ls -la", iso(-1000))]);

    const onWindows = await sync(s, windows, "windows");
    assert.deepEqual(onWindows.changes.map((change) => `${change.id}:${change.scope}`), ["a1:shared"]);
    const onLinux = await sync(s, linux, "linux");
    assert.deepEqual(onLinux.changes.map((change) => change.id), ["a1"]);

    // Windows edits the shared alias; the Mac gets the edit.
    const edited = alias("a1", "gs", "git status -sb", iso(), "shared");
    await sync(s, windows, "windows", [edited], onWindows.revision);
    const back = await sync(s, mac, "macos", [], 2);
    const change = back.changes.find((entry) => entry.id === "a1");
    assert.equal(change.data.customCommand, "git status -sb");
    assert.equal(change.scope, "shared");
  } finally {
    s.stop();
  }
});

test("switching an entry between this OS and all devices moves it", async () => {
  const s = await start();
  try {
    const mac = await s.signIn("Mac");
    const windows = await s.signIn("Windows PC");
    const first = await sync(s, mac, "macos", [alias("a1", "dcu", "docker compose up", iso(-2000))]);
    // Now shared with every device.
    await sync(s, mac, "macos", [alias("a1", "dcu", "docker compose up", iso(-1000), "shared")], first.revision);
    assert.equal(s.store.space("macos").items["alias:a1"].deleted, true, "the Mac-only copy is gone");
    assert.equal(s.store.space("shared").items["alias:a1"].deleted, false);
    const onWindows = await sync(s, windows, "windows");
    assert.deepEqual(onWindows.changes.map((change) => change.id), ["a1"]);

    // Back to Mac only: Windows learns about the removal.
    await sync(s, mac, "macos", [alias("a1", "dcu", "docker compose up", iso(), "platform")], 0);
    assert.equal(s.store.space("shared").items["alias:a1"].deleted, true);
    const removed = await sync(s, windows, "windows", [], onWindows.revision);
    assert.deepEqual(removed.changes.map((change) => `${change.id}:${change.deleted}`), ["a1:true"]);
  } finally {
    s.stop();
  }
});

test("a shared entry and a Mac-only entry with the same name are a conflict", async () => {
  const s = await start();
  try {
    const mac = await s.signIn("Mac");
    const windows = await s.signIn("Windows PC");
    await sync(s, mac, "macos", [alias("m1", "gs", "git status", iso(-1000))]);
    await sync(s, windows, "windows", [alias("w1", "gs", "git status", iso(), "shared")]);
    const browser = await s.signIn("Browser");
    const { conflicts } = (await s.call("/api/overview", undefined, browser)).body;
    assert.equal(conflicts.length, 1);
    assert.equal(conflicts[0].platform, "macos");
    assert.deepEqual(conflicts[0].entries.map((entry) => entry.space).sort(), ["macos", "shared"]);

    // Keeping the shared one removes the Mac-only copy.
    const resolved = await s.call("/api/conflicts/resolve", { platform: "macos", kind: "alias", keepId: "w1" }, browser);
    assert.equal(resolved.status, 200);
    assert.equal(s.store.space("macos").items["alias:m1"].deleted, true);
    assert.equal((await s.call("/api/overview", undefined, browser)).body.conflicts.length, 0);

    const shared = await s.call("/api/items?platform=shared", undefined, browser);
    assert.deepEqual(shared.body.items.map((item) => item.name), ["gs"]);
  } finally {
    s.stop();
  }
});
