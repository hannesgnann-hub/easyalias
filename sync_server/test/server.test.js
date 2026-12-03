const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test, before, after } = require("node:test");
const { createServer } = require("../server");

let server, base, dataDir;
const login = { username: "hannes", password: "secret-password" };

async function call(pathname, body, token) {
  const response = await fetch(base + pathname, {
    method: body === undefined ? "GET" : "POST",
    headers: { "Content-Type": "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
    body: body === undefined ? undefined : JSON.stringify(body)
  });
  return { status: response.status, body: await response.json() };
}

before(async () => {
  dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "easyalias-sync-"));
  ({ server } = createServer({ ...login, dataDir }));
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  base = `http://127.0.0.1:${server.address().port}`;
});

after(() => {
  server.close();
  fs.rmSync(dataDir, { recursive: true, force: true });
});

const alias = (id, name, updatedAt, command = "ls") => ({
  kind: "alias", id, updatedAt, deleted: false,
  data: { id, name, path: "", action: "custom", customCommand: command, commandPreview: command, favorite: false, createdAt: updatedAt, updatedAt, global: true }
});

test("health needs no login", async () => {
  const result = await call("/api/health");
  assert.equal(result.status, 200);
  assert.equal(result.body.name, "easyalias-sync");
});

test("login rejects wrong passwords and sync needs a token", async () => {
  assert.equal((await call("/api/login", { username: "hannes", password: "nope" })).status, 401);
  assert.equal((await call("/api/sync", { platform: "macos", since: 0, changes: [] })).status, 401);
});

test("two devices exchange changes, last write wins and deletes travel", async () => {
  const laptop = (await call("/api/login", login)).body.token;
  const desktop = (await call("/api/login", login)).body.token;

  const first = await call("/api/sync", { platform: "macos", since: 0, changes: [alias("a1", "gs", "2026-12-03T10:00:00.000Z", "git status")] }, laptop);
  assert.equal(first.status, 200);
  assert.equal(first.body.changes.length, 1);

  const pulled = await call("/api/sync", { platform: "macos", since: 0, changes: [] }, desktop);
  assert.equal(pulled.body.changes[0].data.customCommand, "git status");
  const desktopRevision = pulled.body.revision;

  // An older edit loses against the stored newer one.
  const stale = await call("/api/sync", { platform: "macos", since: desktopRevision, changes: [alias("a1", "gs", "2026-12-03T09:00:00.000Z", "old")] }, desktop);
  assert.equal(stale.body.changes.length, 1, "the losing device gets the winning version back");
  assert.equal(stale.body.changes[0].data.customCommand, "git status");

  // A newer edit wins and reaches the other device.
  await call("/api/sync", { platform: "macos", since: desktopRevision, changes: [alias("a1", "gs", "2026-12-03T11:00:00.000Z", "git status -sb")] }, desktop);
  const update = await call("/api/sync", { platform: "macos", since: first.body.revision, changes: [] }, laptop);
  assert.equal(update.body.changes[0].data.customCommand, "git status -sb");

  // Deletions are stored as tombstones.
  await call("/api/sync", { platform: "macos", since: 0, changes: [{ kind: "alias", id: "a1", updatedAt: "2026-12-03T12:00:00.000Z", deleted: true }] }, laptop);
  const deleted = await call("/api/sync", { platform: "macos", since: update.body.revision, changes: [] }, desktop);
  assert.equal(deleted.body.changes[0].deleted, true);
  assert.equal(deleted.body.changes[0].data, null);
});

test("platforms are kept apart", async () => {
  const token = (await call("/api/login", login)).body.token;
  await call("/api/sync", { platform: "windows", since: 0, changes: [alias("w1", "ll", "2026-12-03T10:00:00.000Z", "dir")] }, token);
  const mac = await call("/api/sync", { platform: "macos", since: 0, changes: [] }, token);
  assert.ok(mac.body.changes.every((change) => change.id !== "w1"));
});

test("invalid changes are rejected", async () => {
  const token = (await call("/api/login", login)).body.token;
  assert.equal((await call("/api/sync", { platform: "amiga", since: 0, changes: [] }, token)).status, 400);
  assert.equal((await call("/api/sync", { platform: "macos", since: 0, changes: [{ kind: "alias", id: "x", updatedAt: "soon", deleted: false, data: {} }] }, token)).status, 400);
});

test("logout revokes the token and data survives a restart", async () => {
  const token = (await call("/api/login", login)).body.token;
  assert.equal((await call("/api/logout", {}, token)).status, 200);
  assert.equal((await call("/api/sync", { platform: "macos", since: 0, changes: [] }, token)).status, 401);

  const { store } = createServer({ ...login, dataDir });
  assert.ok(store.data.revision >= 3);
  const { store: renamed } = createServer({ username: "other", password: "another-password", dataDir });
  assert.equal(renamed.data.tokens.length, 0, "changing the login signs every device out");
});

test("dashboard page is served with a strict content security policy", async () => {
  const response = await fetch(base + "/");
  assert.equal(response.status, 200);
  assert.match(response.headers.get("content-security-policy"), /script-src 'self'/);
  assert.match(await response.text(), /EasyAlias Sync/);
  assert.equal((await fetch(base + "/dashboard.js")).status, 200);
  assert.equal((await fetch(base + "/../server.js")).status, 404);
});

test("dashboard API: overview, items, remove an entry and sign a device out", async () => {
  const device = (await call("/api/login", { ...login, device: "MacBook" })).body.token;
  const browser = (await call("/api/login", { ...login, kind: "dashboard", device: "Web dashboard" })).body.token;
  await call("/api/sync", { platform: "linux", since: 0, changes: [alias("l1", "ll", "2026-12-03T10:00:00.000Z", "ls -la")] }, device);

  const overview = (await call("/api/overview", undefined, browser)).body;
  assert.equal(overview.platforms.linux.aliases, 1);
  const macbook = overview.devices.find((entry) => entry.name === "MacBook");
  assert.equal(macbook.platform, "linux");
  assert.ok(overview.devices.some((entry) => entry.current && entry.kind === "dashboard"));

  const items = (await call("/api/items?platform=linux", undefined, browser)).body.items;
  assert.equal(items[0].data.name, "ll");

  assert.equal((await call("/api/items/delete", { platform: "linux", kind: "alias", id: "l1" }, browser)).status, 200);
  const after = (await call("/api/sync", { platform: "linux", since: 0, changes: [] }, device)).body;
  assert.equal(after.changes.find((change) => change.id === "l1").deleted, true);
  const activity = (await call("/api/overview", undefined, browser)).body.recent.find((entry) => entry.id === "l1");
  assert.equal(activity.name, "ll", "deleted entries keep their name for the activity list");

  assert.equal((await call("/api/devices/revoke", { id: macbook.id }, browser)).status, 200);
  assert.equal((await call("/api/sync", { platform: "linux", since: 0, changes: [] }, device)).status, 401);
});
