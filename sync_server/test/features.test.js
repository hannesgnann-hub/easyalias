const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test } = require("node:test");
const { createServer, MAX_FAILED_LOGINS } = require("../server");

const login = { username: "hannes", password: "secret-password" };

async function start(options = {}) {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "easyalias-sync-"));
  const instance = createServer({ ...login, dataDir, ...options });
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
  return { ...instance, base, call, signIn, stop, dataDir };
}

const iso = (offsetMs = 0) => new Date(Date.now() + offsetMs).toISOString();
const alias = (id, name, command, updatedAt) => ({
  kind: "alias", id, updatedAt, deleted: false,
  data: { id, name, path: "", action: "custom", customCommand: command, commandPreview: command, favorite: false, createdAt: updatedAt, updatedAt, global: true }
});

test("a device with a clock two hours ahead cannot win with stale edits", async () => {
  const s = await start();
  try {
    const fast = await s.signIn("Fast clock Mac");
    const normal = await s.signIn("Normal Mac");
    const twoHours = 2 * 60 * 60 * 1000;
    // Edited "now" on the fast Mac, which reports a time two hours ahead.
    await s.call("/api/sync", { platform: "macos", since: 0, clientTime: iso(twoHours), changes: [alias("a1", "gs", "old", iso(twoHours))] }, fast);
    const stored = s.store.space("macos").items["alias:a1"];
    assert.ok(Math.abs(Date.parse(stored.updatedAt) - Date.now()) < 5000, "timestamp corrected to server time");
    assert.equal(stored.data.updatedAt, stored.updatedAt);

    // A later edit on a correct clock must win.
    await new Promise((resolve) => setTimeout(resolve, 20));
    const result = await s.call("/api/sync", { platform: "macos", since: 0, clientTime: iso(), changes: [alias("a1", "gs", "new", iso())] }, normal);
    assert.equal(result.body.changes.find((change) => change.id === "a1").data.customCommand, "new");

    const browser = await s.signIn("Browser");
    const devices = (await s.call("/api/overview", undefined, browser)).body.devices;
    const flagged = devices.find((device) => device.name === "Fast clock Mac");
    assert.ok(flagged.clockOffsetMs > 60 * 60 * 1000, "the dashboard sees the wrong clock");
    assert.equal(devices.find((device) => device.name === "Normal Mac").clockOffsetMs, 0);
  } finally {
    s.stop();
  }
});

test("too many wrong passwords lock the address out", async () => {
  const s = await start();
  try {
    for (let attempt = 0; attempt < MAX_FAILED_LOGINS - 1; attempt += 1) {
      s.guard.fail("127.0.0.1");
    }
    assert.equal((await s.call("/api/login", { username: "hannes", password: "nope" })).status, 401);
    const locked = await s.call("/api/login", login);
    assert.equal(locked.status, 429, "even the right password is refused while locked");
    assert.match(locked.body.error, /Try again in 15 minutes/);
  } finally {
    s.stop();
  }
});

test("daily backups are written, listed, downloadable and restorable", async () => {
  const s = await start({ backupKeep: 3 });
  try {
    const device = await s.signIn("Mac");
    assert.equal(s.store.backupFiles().length, 1, "a backup is written when the server starts");
    s.store.dailyBackup();
    assert.equal(s.store.backupFiles().length, 1, "only one automatic backup per day");

    await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("a1", "gs", "git status", iso(-1000))] }, device);
    const manual = (await s.call("/api/backups/create", {}, device)).body.name;
    const download = await fetch(`${s.base}/api/backups/download?name=${manual}`, { headers: { Authorization: `Bearer ${device}` } });
    assert.match(download.headers.get("content-disposition"), /attachment/);
    assert.equal((await download.json()).spaces.macos.items["alias:a1"].data.customCommand, "git status");

    // Afterwards the alias changes and a second one appears...
    const synced = await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("a1", "gs", "changed", iso()), alias("a2", "ll", "ls -la", iso())] }, device);
    // ...restoring brings the old state back to every device.
    assert.equal((await s.call("/api/backups/restore", { name: manual }, device)).status, 200);
    const after = await s.call("/api/sync", { platform: "macos", since: synced.body.revision, changes: [] }, device);
    const byId = Object.fromEntries(after.body.changes.map((change) => [change.id, change]));
    assert.equal(byId.a1.data.customCommand, "git status");
    assert.equal(byId.a2.deleted, true);
    assert.ok(s.store.backupFiles().some((file) => file.name.includes("before-restore")));

    for (let index = 0; index < 5; index += 1) s.store.createBackup("manual");
    assert.equal(s.store.backupFiles().length, 3, "old backups are pruned");
    assert.equal((await s.call("/api/backups/restore", { name: "../store.json" }, device)).status, 400);
  } finally {
    s.stop();
  }
});

test("changes are pushed instantly over server-sent events", async () => {
  const s = await start();
  try {
    const laptop = await s.signIn("Laptop");
    const desktop = await s.signIn("Desktop");
    const controller = new AbortController();
    const response = await fetch(`${s.base}/api/events?platform=macos`, { headers: { Authorization: `Bearer ${desktop}` }, signal: controller.signal });
    assert.equal(response.headers.get("content-type"), "text/event-stream; charset=utf-8");
    const reader = response.body.getReader();
    const received = (async () => {
      let text = "";
      while (!text.includes("event: change")) text += new TextDecoder().decode((await reader.read()).value);
      return text;
    })();
    await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("a1", "gs", "git status", iso())] }, laptop);
    const text = await Promise.race([received, new Promise((_, reject) => setTimeout(() => reject(new Error("no event")), 2000))]);
    assert.match(text, /"platform":"macos"/);
    controller.abort();
    assert.equal((await fetch(`${s.base}/api/events`)).status, 401, "events need a login");
  } finally {
    s.stop();
  }
});

test("version history keeps older versions and can restore them", async () => {
  const s = await start();
  try {
    const device = await s.signIn("Mac");
    await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("a1", "gs", "v1", iso(-3000))] }, device);
    await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("a1", "gs", "v2", iso(-2000))] }, device);
    await s.call("/api/sync", { platform: "macos", since: 0, changes: [{ kind: "alias", id: "a1", updatedAt: iso(-1000), deleted: true }] }, device);

    const removed = (await s.call("/api/items?platform=macos&deleted=1", undefined, device)).body.items;
    assert.equal(removed[0].name, "gs");
    assert.deepEqual(removed[0].history.map((version) => version.data?.customCommand), ["v2", "v1"]);
    assert.equal(removed[0].history[0].by, "Mac");

    assert.equal((await s.call("/api/items/restore-version", { platform: "macos", kind: "alias", id: "a1", index: 1 }, device)).status, 200);
    const live = (await s.call("/api/items?platform=macos", undefined, device)).body.items;
    assert.equal(live[0].data.customCommand, "v1");
    assert.equal(live[0].history.length, 3);
  } finally {
    s.stop();
  }
});

test("same-named entries show up as conflicts and can be resolved", async () => {
  const s = await start();
  try {
    const laptop = await s.signIn("Laptop");
    const desktop = await s.signIn("Desktop");
    await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("l1", "gs", "git status", iso(-2000))] }, laptop);
    const desktopSync = await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("d1", "gs", "git status -sb", iso(-1000))] }, desktop);

    const conflicts = (await s.call("/api/overview", undefined, laptop)).body.conflicts;
    assert.equal(conflicts.length, 1);
    assert.deepEqual(conflicts[0].entries.map((entry) => entry.by).sort(), ["Desktop", "Laptop"]);

    assert.equal((await s.call("/api/conflicts/resolve", { platform: "macos", kind: "alias", keepId: "l1" }, laptop)).status, 200);
    assert.equal((await s.call("/api/overview", undefined, laptop)).body.conflicts.length, 0);
    // The desktop first gets its own copy removed, then the kept one.
    const after = (await s.call("/api/sync", { platform: "macos", since: desktopSync.body.revision, changes: [] }, desktop)).body.changes;
    assert.deepEqual(after.map((change) => `${change.id}:${change.deleted}`), ["d1:true", "l1:false"]);
  } finally {
    s.stop();
  }
});

test("old deletion markers are cleaned up and long-offline devices resync fully", async () => {
  const s = await start({ tombstoneDays: 30 });
  try {
    const device = await s.signIn("Mac");
    const first = await s.call("/api/sync", { platform: "macos", since: 0, changes: [alias("a1", "gs", "git status", iso(-2000)), alias("a2", "ll", "ls", iso(-2000))] }, device);
    await s.call("/api/sync", { platform: "macos", since: first.body.revision, changes: [{ kind: "alias", id: "a2", updatedAt: iso(-1000), deleted: true }] }, device);

    assert.equal(s.store.purgeTombstones(Date.now() + 10 * 24 * 60 * 60 * 1000), 0, "kept while younger than 30 days");
    assert.equal(s.store.purgeTombstones(Date.now() + 31 * 24 * 60 * 60 * 1000), 1);
    assert.equal(s.store.space("macos").items["alias:a2"], undefined);

    const stale = await s.call("/api/sync", { platform: "macos", since: first.body.revision, changes: [] }, device);
    assert.equal(stale.body.fullResync, true);
    assert.deepEqual(stale.body.changes.map((change) => change.id), ["a1"]);
    const current = await s.call("/api/sync", { platform: "macos", since: stale.body.revision, changes: [] }, device);
    assert.equal(current.body.fullResync, false);
  } finally {
    s.stop();
  }
});
