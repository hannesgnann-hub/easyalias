// EasyAlias Sync Server
//
// A small, dependency-free HTTP server that keeps the "global" aliases and
// automations of several EasyAlias installations in step. It is meant to run
// on a home server (e.g. a Raspberry Pi) in Docker.
//
// Protocol (JSON over HTTP, Bearer token after login):
//   GET  /api/health                         -> { ok, name, protocol }
//   POST /api/login  { username, password, device?, kind? } -> { token }
//   POST /api/logout                         -> { ok }
//   POST /api/sync   { platform, since, clientTime, changes: [{ ..., scope }] }
//     -> { revision, fullResync, changes: [{ kind, id, updatedAt, deleted, data, revision, scope }] }
//   GET  /api/events?platform=macos          -> Server-Sent Events: "change" on every update
//
// Web dashboard (served at /, same login):
//   GET  /api/overview                       -> counts, devices, conflicts, activity
//   GET  /api/items?platform=&deleted=1      -> entries with their version history
//   POST /api/items/delete                   -> removes an entry everywhere
//   POST /api/items/restore-version          -> brings back an older version
//   POST /api/conflicts/resolve              -> keeps one of several same-named entries
//   POST /api/devices/revoke                 -> signs a device out
//   GET  /api/backups, POST /api/backups/create, GET /api/backups/download, POST /api/backups/restore
//
// Conflicts are resolved per item by "last write wins" on `updatedAt`, after
// correcting the sending device's clock. Each operating system (macos, linux,
// windows) has its own space, because a zsh alias does not work in cmd.exe.
// Entries the user marks "All my devices" (git, docker, npm …) live in the
// extra "shared" space that every operating system syncs as well. A change's
// `scope` is "platform" (default) or "shared".

"use strict";

const crypto = require("node:crypto");
const fs = require("node:fs");
const http = require("node:http");
const path = require("node:path");

const PROTOCOL_VERSION = 3;
const PLATFORMS = new Set(["macos", "linux", "windows"]);
// Entries for every operating system.
const SHARED = "shared";
const SPACES = new Set([...PLATFORMS, SHARED]);
const KINDS = new Set(["alias", "automation"]);
const MAX_BODY_BYTES = 5 * 1024 * 1024;
const MAX_ITEM_BYTES = 256 * 1024;
const MAX_ITEMS_PER_PLATFORM = 10000;
const HISTORY_LENGTH = 20;
const DAY_MS = 24 * 60 * 60 * 1000;

// Clocks: a device whose clock is more than this far off gets its timestamps
// corrected and is flagged in the dashboard.
const CLOCK_TOLERANCE_MS = 60 * 1000;

// Sign-in protection: after MAX_FAILED_LOGINS wrong attempts from one address
// within the window, that address is locked out for LOGIN_LOCK_MS.
const FAILED_LOGIN_DELAY_MS = 1000;
const MAX_FAILED_LOGINS = 5;
const LOGIN_WINDOW_MS = 15 * 60 * 1000;
const LOGIN_LOCK_MS = 15 * 60 * 1000;

// Browser sessions end after a week without use; app devices stay signed in.
const DASHBOARD_SESSION_IDLE_MS = 7 * DAY_MS;
const EVENT_HEARTBEAT_MS = 25 * 1000;
const MAINTENANCE_INTERVAL_MS = 60 * 60 * 1000;

const DASHBOARD_DIR = path.join(__dirname, "dashboard");
const DASHBOARD_FILES = {
  "/": ["index.html", "text/html; charset=utf-8"],
  "/index.html": ["index.html", "text/html; charset=utf-8"],
  "/dashboard.css": ["dashboard.css", "text/css; charset=utf-8"],
  "/dashboard.js": ["dashboard.js", "text/javascript; charset=utf-8"],
  "/favicon.svg": ["favicon.svg", "image/svg+xml"]
};
// Only our own files may run on the dashboard page.
const DASHBOARD_CSP = "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

function cleanName(value, fallback) {
  return typeof value === "string" && value.trim() ? value.trim().slice(0, 80) : fallback;
}

function sha256(value) {
  return crypto.createHash("sha256").update(value).digest("hex");
}

function safeEqual(left, right) {
  const a = Buffer.from(sha256(String(left)), "hex");
  const b = Buffer.from(sha256(String(right)), "hex");
  return crypto.timingSafeEqual(a, b);
}

function validTimestamp(value) {
  return typeof value === "string" && value.length <= 64 && !Number.isNaN(Date.parse(value));
}

function nowIso() {
  return new Date().toISOString();
}

function itemName(item) {
  return item?.data?.name ?? item?.name ?? null;
}

class HttpError extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

// ----- storage ----------------------------------------------------------------

class Store {
  constructor(dataDir, credentialFingerprint, options = {}) {
    this.dataDir = dataDir;
    this.file = path.join(dataDir, "store.json");
    this.backupDir = path.join(dataDir, "backups");
    this.backupKeep = options.backupKeep ?? 14;
    this.tombstoneDays = options.tombstoneDays ?? 90;
    this.listeners = new Set();
    this.data = { revision: 0, purgedRevision: 0, credential: "", tokens: [], spaces: {} };
    if (fs.existsSync(this.file)) {
      this.data = { ...this.data, ...JSON.parse(fs.readFileSync(this.file, "utf8")) };
    }
    // Changing the username or password signs every device out.
    if (this.data.credential !== credentialFingerprint) {
      this.data.credential = credentialFingerprint;
      this.data.tokens = [];
      this.save();
    }
  }

  save() {
    fs.mkdirSync(this.dataDir, { recursive: true });
    const temporary = `${this.file}.tmp`;
    fs.writeFileSync(temporary, JSON.stringify(this.data));
    fs.renameSync(temporary, this.file);
  }

  // ----- sessions -----

  // kind: "device" (an EasyAlias app) or "dashboard" (a browser session).
  createToken(kind, name) {
    const token = crypto.randomBytes(32).toString("hex");
    const now = nowIso();
    this.data.tokens.push({
      id: crypto.randomBytes(6).toString("hex"),
      hash: sha256(token),
      kind,
      name,
      platform: null,
      clockOffsetMs: 0,
      createdAt: now,
      lastSeenAt: now
    });
    this.save();
    return token;
  }

  session(token) {
    if (!token) return null;
    this.expireDashboardSessions();
    const hash = sha256(token);
    const entry = this.data.tokens.find((candidate) => candidate.hash === hash);
    if (entry && !entry.id) entry.id = crypto.randomBytes(6).toString("hex");
    return entry ?? null;
  }

  expireDashboardSessions() {
    const cutoff = Date.now() - DASHBOARD_SESSION_IDLE_MS;
    const before = this.data.tokens.length;
    this.data.tokens = this.data.tokens.filter(
      (entry) => entry.kind !== "dashboard" || Date.parse(entry.lastSeenAt ?? entry.createdAt) > cutoff
    );
    if (this.data.tokens.length !== before) this.save();
  }

  touch(session, platform) {
    session.lastSeenAt = nowIso();
    if (platform) session.platform = platform;
  }

  revokeToken(token) {
    const hash = sha256(token);
    this.data.tokens = this.data.tokens.filter((entry) => entry.hash !== hash);
    this.save();
  }

  revokeById(id) {
    const before = this.data.tokens.length;
    this.data.tokens = this.data.tokens.filter((entry) => entry.id !== id);
    if (this.data.tokens.length === before) throw new HttpError(404, "This device is not signed in.");
    this.save();
  }

  // ----- items -----

  space(platform) {
    if (!this.data.spaces[platform]) this.data.spaces[platform] = { items: {} };
    return this.data.spaces[platform];
  }

  // Writes a new version of an item and keeps the old one in its history.
  writeItem(platform, kind, id, { updatedAt, deleted, data, by }) {
    const space = this.space(platform);
    const key = `${kind}:${id}`;
    const existing = space.items[key];
    if (!existing && Object.keys(space.items).length >= MAX_ITEMS_PER_PLATFORM) {
      throw new HttpError(413, "Too many items stored for this platform.");
    }
    const history = existing ? [versionOf(existing), ...(existing.history ?? [])].slice(0, HISTORY_LENGTH) : [];
    this.data.revision += 1;
    const item = {
      kind,
      id,
      updatedAt,
      deleted,
      data: deleted ? null : data,
      // Kept for the dashboard after a deletion.
      name: deleted ? itemName(existing) : data?.name ?? null,
      by: by ?? null,
      revision: this.data.revision,
      history
    };
    space.items[key] = item;
    return item;
  }

  // Re-sends an item unchanged so every device receives it again.
  reemit(item) {
    this.data.revision += 1;
    item.revision = this.data.revision;
  }

  // Applies incoming changes (last write wins, clock-corrected) and returns
  // everything the device has not seen yet.
  sync(session, platform, since, changes, clientTime) {
    const now = Date.now();
    // How far the device's clock is off. Only trusted when it is clearly off,
    // so network delay does not shift timestamps.
    let offset = 0;
    if (validTimestamp(clientTime)) {
      const measured = Date.parse(clientTime) - now;
      offset = Math.abs(measured) > CLOCK_TOLERANCE_MS ? measured : 0;
      session.clockOffsetMs = offset;
    }
    const correct = (timestamp) => new Date(Math.min(Date.parse(timestamp) - offset, now)).toISOString();

    const rejected = new Set();
    const touched = new Set();
    for (const change of changes) {
      const target = change.scope === "shared" ? SHARED : platform;
      const other = target === SHARED ? platform : SHARED;
      const key = `${change.kind}:${change.id}`;
      const updatedAt = correct(change.updatedAt);
      const existing = this.space(target).items[key];
      if (existing && Date.parse(existing.updatedAt) >= Date.parse(updatedAt)) {
        // The device lost: make sure it hears about the version that won.
        rejected.add(`${target}|${key}`);
        continue;
      }
      // Moved between "all my Macs" and "all my devices": the copy in the
      // other space is removed, so no device keeps both.
      const moved = this.space(other).items[key];
      if (!change.deleted && moved && !moved.deleted) {
        this.writeItem(other, change.kind, change.id, { updatedAt, deleted: true, data: null, by: session.name });
        touched.add(other);
      }
      // The stored copy carries the corrected time, so every device agrees on it.
      const data = change.data ? { ...change.data, updatedAt } : null;
      this.writeItem(target, change.kind, change.id, { updatedAt, deleted: change.deleted, data, by: session.name });
      touched.add(target);
    }
    if (touched.size) this.save();
    for (const space of touched) this.notify(space);

    // A device that has not synced since before old deletions were cleaned up
    // gets the complete list, so it can tell what was removed meanwhile.
    const fullResync = since > 0 && since < (this.data.purgedRevision ?? 0);
    const outgoing = [];
    for (const [space, scope] of [[platform, "platform"], [SHARED, "shared"]]) {
      for (const [key, item] of Object.entries(this.space(space).items)) {
        if (fullResync || item.revision > since || rejected.has(`${space}|${key}`)) outgoing.push({ item, scope });
      }
    }
    const result = outgoing
      .sort((left, right) => left.item.revision - right.item.revision)
      .map(({ item: { kind, id, updatedAt, deleted, data, revision }, scope }) => ({ kind, id, updatedAt, deleted, data, revision, scope }));
    return { revision: this.data.revision, fullResync, changes: result };
  }

  deleteItem(platform, kind, id, by) {
    const existing = this.space(platform).items[`${kind}:${id}`];
    if (!existing || existing.deleted) throw new HttpError(404, "This entry no longer exists.");
    this.writeItem(platform, kind, id, { updatedAt: nowIso(), deleted: true, data: null, by });
    this.save();
    this.notify(platform);
  }

  restoreVersion(platform, kind, id, index, by) {
    const existing = this.space(platform).items[`${kind}:${id}`];
    const version = existing?.history?.[index];
    if (!version) throw new HttpError(404, "This version no longer exists.");
    this.writeItem(platform, kind, id, { updatedAt: nowIso(), deleted: version.deleted, data: version.data, by });
    this.save();
    this.notify(platform);
  }

  // Same name, different entries: usually the same alias created on two
  // devices before they were synced.
  // An entry for all devices also clashes with a same-named one of a single
  // operating system, because both end up on those computers.
  conflictSpaces(space) {
    return space === SHARED ? [SHARED] : [space, SHARED];
  }

  conflicts() {
    const result = [];
    for (const space of SPACES) {
      const groups = new Map();
      for (const candidate of this.conflictSpaces(space)) {
        for (const item of Object.values(this.space(candidate).items)) {
          if (item.deleted || !item.data?.name) continue;
          const key = `${item.kind}:${item.data.name}`;
          if (!groups.has(key)) groups.set(key, []);
          groups.get(key).push({ item, space: candidate });
        }
      }
      for (const [key, entries] of groups) {
        if (entries.length < 2) continue;
        // Clashes only among shared entries are reported once, under "shared".
        if (space !== SHARED && entries.every((entry) => entry.space === SHARED)) continue;
        result.push({
          platform: space,
          kind: entries[0].item.kind,
          name: key.slice(key.indexOf(":") + 1),
          entries: entries
            .sort((left, right) => (right.item.updatedAt > left.item.updatedAt ? 1 : -1))
            .map(({ item, space: from }) => ({ id: item.id, space: from, by: item.by, updatedAt: item.updatedAt, data: item.data }))
        });
      }
    }
    return result;
  }

  resolveConflict(platform, kind, keepId, by) {
    const spaces = this.conflictSpaces(platform);
    const keepSpace = spaces.find((space) => this.space(space).items[`${kind}:${keepId}`]);
    const keep = keepSpace && this.space(keepSpace).items[`${kind}:${keepId}`];
    if (!keep || keep.deleted) throw new HttpError(404, "This entry no longer exists.");
    const others = spaces.flatMap((space) =>
      Object.values(this.space(space).items)
        .filter((item) => item.kind === kind && !item.deleted && item.data?.name === keep.data?.name)
        .filter((item) => !(space === keepSpace && item.id === keepId))
        .map((item) => ({ item, space }))
    );
    if (!others.length) throw new HttpError(409, "There is no conflict for this name anymore.");
    for (const { item, space } of others) {
      this.writeItem(space, kind, item.id, { updatedAt: nowIso(), deleted: true, data: null, by });
    }
    // Devices that skipped the kept entry because of the name clash get it again,
    // after the deletions above.
    this.reemit(keep);
    this.save();
    for (const space of spaces) this.notify(space);
  }

  // ----- maintenance -----

  // Deleted entries are remembered so every device learns about the deletion.
  // After `tombstoneDays` they are dropped; devices that were offline longer
  // than that get a full resync instead.
  purgeTombstones(now = Date.now()) {
    const cutoff = now - this.tombstoneDays * DAY_MS;
    let purged = 0;
    for (const platform of SPACES) {
      const items = this.space(platform).items;
      for (const [key, item] of Object.entries(items)) {
        if (item.deleted && Date.parse(item.updatedAt) < cutoff) {
          this.data.purgedRevision = Math.max(this.data.purgedRevision ?? 0, item.revision);
          delete items[key];
          purged += 1;
        }
      }
    }
    if (purged) this.save();
    return purged;
  }

  backupFiles() {
    if (!fs.existsSync(this.backupDir)) return [];
    return fs
      .readdirSync(this.backupDir)
      .filter((name) => /^store-[\w.-]+\.json$/.test(name))
      .map((name) => {
        const stat = fs.statSync(path.join(this.backupDir, name));
        return { name, createdAt: stat.mtime.toISOString(), bytes: stat.size };
      })
      .sort((left, right) => (right.createdAt > left.createdAt ? 1 : -1));
  }

  snapshot() {
    return { format: "easyalias-sync-backup", version: 1, createdAt: nowIso(), revision: this.data.revision, spaces: this.data.spaces };
  }

  createBackup(label) {
    fs.mkdirSync(this.backupDir, { recursive: true });
    const stamp = nowIso().replace(/[:.]/g, "-");
    const name = `store-${stamp}${label ? `-${label}` : ""}.json`;
    fs.writeFileSync(path.join(this.backupDir, name), JSON.stringify(this.snapshot()));
    // Keep the newest automatic backups; labeled ones (manual, before-restore)
    // count toward the same limit so the folder cannot grow forever.
    for (const old of this.backupFiles().slice(this.backupKeep)) {
      fs.rmSync(path.join(this.backupDir, old.name), { force: true });
    }
    return name;
  }

  // One automatic backup per day.
  dailyBackup() {
    const today = nowIso().slice(0, 10);
    if (!this.backupFiles().some((file) => file.name.startsWith(`store-${today}`))) this.createBackup("daily");
  }

  readBackup(name) {
    if (!/^store-[\w.-]+\.json$/.test(name)) throw new HttpError(400, "Invalid backup name.");
    const file = path.join(this.backupDir, name);
    if (!fs.existsSync(file)) throw new HttpError(404, "This backup does not exist.");
    return JSON.parse(fs.readFileSync(file, "utf8"));
  }

  // Makes the backup the current state on every device: restored entries win
  // against whatever the devices have, entries missing in the backup are
  // removed (into the devices' Trash).
  restore(backup, by) {
    if (backup?.format !== "easyalias-sync-backup" || typeof backup.spaces !== "object") {
      throw new HttpError(400, "This is not an EasyAlias Sync backup.");
    }
    this.createBackup("before-restore");
    const now = nowIso();
    for (const platform of SPACES) {
      const target = backup.spaces?.[platform]?.items ?? {};
      const current = this.space(platform).items;
      for (const [key, item] of Object.entries(current)) {
        if (!item.deleted && (!target[key] || target[key].deleted)) {
          this.writeItem(platform, item.kind, item.id, { updatedAt: now, deleted: true, data: null, by });
        }
      }
      for (const item of Object.values(target)) {
        if (item.deleted || !KINDS.has(item.kind) || typeof item.id !== "string" || !item.data) continue;
        this.writeItem(platform, item.kind, item.id, { updatedAt: now, deleted: false, data: { ...item.data, updatedAt: now }, by });
      }
      this.notify(platform);
    }
    this.save();
  }

  // ----- live updates -----

  notify(platform) {
    const message = `event: change\ndata: ${JSON.stringify({ platform, revision: this.data.revision })}\n\n`;
    for (const listener of this.listeners) {
      // Shared entries concern every operating system.
      if (listener.platform === "all" || listener.platform === platform || platform === SHARED) listener.response.write(message);
    }
  }

  // ----- dashboard -----

  overview(currentSession) {
    const platforms = {};
    const recent = [];
    for (const platform of SPACES) {
      const items = Object.values(this.space(platform).items);
      const live = items.filter((item) => !item.deleted);
      platforms[platform] = {
        aliases: live.filter((item) => item.kind === "alias").length,
        automations: live.filter((item) => item.kind === "automation").length,
        deleted: items.length - live.length,
        lastChangeAt: items.reduce((latest, item) => (!latest || item.updatedAt > latest ? item.updatedAt : latest), null)
      };
      for (const item of items) {
        recent.push({ platform, kind: item.kind, id: item.id, name: itemName(item), deleted: item.deleted, by: item.by ?? null, updatedAt: item.updatedAt, revision: item.revision });
      }
    }
    recent.sort((left, right) => right.revision - left.revision);
    let dataBytes = 0;
    try {
      dataBytes = fs.statSync(this.file).size;
    } catch {
      // Not written yet.
    }
    return {
      revision: this.data.revision,
      dataBytes,
      platforms,
      conflicts: this.conflicts(),
      recent: recent.slice(0, 25),
      tombstoneDays: this.tombstoneDays,
      // App devices plus this browser; other browser sessions expire on their own.
      devices: this.data.tokens
        .filter((entry) => (entry.kind ?? "device") === "device" || entry === currentSession)
        .map((entry) => ({
          id: entry.id,
          kind: entry.kind ?? "device",
          name: entry.name ?? "Unnamed device",
          platform: entry.platform ?? null,
          clockOffsetMs: entry.clockOffsetMs ?? 0,
          createdAt: entry.createdAt,
          lastSeenAt: entry.lastSeenAt ?? entry.createdAt,
          current: entry === currentSession
        }))
    };
  }

  items(platform, includeDeleted) {
    return Object.values(this.space(platform).items)
      .filter((item) => (includeDeleted ? item.deleted : !item.deleted))
      .sort((left, right) => (right.updatedAt > left.updatedAt ? 1 : -1))
      .map((item) => ({
        kind: item.kind,
        id: item.id,
        name: itemName(item),
        updatedAt: item.updatedAt,
        deleted: item.deleted,
        by: item.by ?? null,
        data: item.data,
        history: item.history ?? []
      }));
  }
}

function versionOf(item) {
  return { updatedAt: item.updatedAt, deleted: item.deleted, data: item.data, by: item.by ?? null };
}

// ----- sign-in protection -------------------------------------------------------

class LoginGuard {
  constructor() {
    this.attempts = new Map();
  }

  check(address, now = Date.now()) {
    const entry = this.attempts.get(address);
    if (entry?.lockedUntil > now) {
      const minutes = Math.ceil((entry.lockedUntil - now) / 60000);
      throw new HttpError(429, `Too many failed sign-ins. Try again in ${minutes} minute${minutes === 1 ? "" : "s"}.`);
    }
  }

  fail(address, now = Date.now()) {
    let entry = this.attempts.get(address);
    if (!entry || now - entry.firstAt > LOGIN_WINDOW_MS) entry = { count: 0, firstAt: now, lockedUntil: 0 };
    entry.count += 1;
    if (entry.count >= MAX_FAILED_LOGINS) {
      entry.lockedUntil = now + LOGIN_LOCK_MS;
      entry.count = 0;
      entry.firstAt = now;
      console.warn(`Sign-ins from ${address} locked for ${LOGIN_LOCK_MS / 60000} minutes after repeated failures.`);
    }
    this.attempts.set(address, entry);
    // Forget old entries so the map cannot grow without bound.
    for (const [key, value] of this.attempts) {
      if (now - value.firstAt > LOGIN_WINDOW_MS && value.lockedUntil < now) this.attempts.delete(key);
    }
  }

  succeed(address) {
    this.attempts.delete(address);
  }
}

// ----- http -------------------------------------------------------------------

function sendJson(response, status, body) {
  const json = JSON.stringify(body);
  response.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(json),
    "Cache-Control": "no-store"
  });
  response.end(json);
}

function readJson(request) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let size = 0;
    request.on("data", (chunk) => {
      size += chunk.length;
      if (size > MAX_BODY_BYTES) {
        reject(new HttpError(413, "Request body is too large."));
        request.destroy();
        return;
      }
      chunks.push(chunk);
    });
    request.on("end", () => {
      try {
        resolve(chunks.length ? JSON.parse(Buffer.concat(chunks).toString("utf8")) : {});
      } catch {
        reject(new HttpError(400, "Request body is not valid JSON."));
      }
    });
    request.on("error", reject);
  });
}

function bearerToken(request) {
  const header = request.headers.authorization || "";
  return header.startsWith("Bearer ") ? header.slice(7).trim() : "";
}

function clientAddress(request, trustProxy) {
  if (trustProxy) {
    const forwarded = String(request.headers["x-forwarded-for"] || "").split(",")[0].trim();
    if (forwarded) return forwarded;
  }
  return request.socket.remoteAddress || "unknown";
}

function validateChanges(changes) {
  if (!Array.isArray(changes)) throw new HttpError(400, "changes must be a list.");
  return changes.map((change) => {
    if (!change || typeof change !== "object") throw new HttpError(400, "Invalid change.");
    const { kind, id, updatedAt, deleted, data, scope } = change;
    if (scope !== undefined && scope !== "platform" && scope !== "shared") throw new HttpError(400, "Unknown scope.");
    if (!KINDS.has(kind)) throw new HttpError(400, "Unknown item kind.");
    if (typeof id !== "string" || !id.trim() || id.length > 200) throw new HttpError(400, "Invalid item id.");
    if (!validTimestamp(updatedAt)) throw new HttpError(400, "Invalid updatedAt timestamp.");
    if (deleted !== true && deleted !== false) throw new HttpError(400, "deleted must be true or false.");
    if (!deleted) {
      if (!data || typeof data !== "object" || Array.isArray(data)) throw new HttpError(400, "Missing item data.");
      if (Buffer.byteLength(JSON.stringify(data)) > MAX_ITEM_BYTES) throw new HttpError(413, "An item is too large.");
    }
    return { kind, id, updatedAt, deleted, data: deleted ? null : data, scope: scope ?? "platform" };
  });
}

function requireEntry(body) {
  if (!SPACES.has(body.platform) || !KINDS.has(body.kind) || typeof body.id !== "string") {
    throw new HttpError(400, "Invalid entry.");
  }
}

function sendDashboardFile(response, pathname) {
  const [file, type] = DASHBOARD_FILES[pathname];
  let content;
  try {
    content = fs.readFileSync(path.join(DASHBOARD_DIR, file));
  } catch {
    throw new HttpError(404, "Not found.");
  }
  response.writeHead(200, {
    "Content-Type": type,
    "Content-Length": content.length,
    "Content-Security-Policy": DASHBOARD_CSP,
    "X-Content-Type-Options": "nosniff",
    "Referrer-Policy": "no-referrer",
    "Cache-Control": "no-cache"
  });
  response.end(content);
}

function openEventStream(store, request, response, platform) {
  response.writeHead(200, {
    "Content-Type": "text/event-stream; charset=utf-8",
    "Cache-Control": "no-store",
    Connection: "keep-alive",
    // Tells nginx not to buffer the stream when the server sits behind it.
    "X-Accel-Buffering": "no"
  });
  response.write(`event: ready\ndata: ${JSON.stringify({ revision: store.data.revision })}\n\n`);
  const listener = { platform, response };
  store.listeners.add(listener);
  const heartbeat = setInterval(() => response.write(": ping\n\n"), EVENT_HEARTBEAT_MS);
  request.on("close", () => {
    clearInterval(heartbeat);
    store.listeners.delete(listener);
  });
}

function createServer({ username, password, dataDir, backupKeep, tombstoneDays, trustProxy = false }) {
  const store = new Store(dataDir, sha256(`${username}\n${password}`), { backupKeep, tombstoneDays });
  const guard = new LoginGuard();
  const startedAt = nowIso();

  const server = http.createServer(async (request, response) => {
    try {
      const url = new URL(request.url, "http://localhost");

      if (request.method === "GET" && DASHBOARD_FILES[url.pathname]) {
        return sendDashboardFile(response, url.pathname);
      }

      if (request.method === "GET" && url.pathname === "/api/health") {
        return sendJson(response, 200, { ok: true, name: "easyalias-sync", protocol: PROTOCOL_VERSION, time: nowIso() });
      }

      if (request.method === "POST" && url.pathname === "/api/login") {
        const address = clientAddress(request, trustProxy);
        guard.check(address);
        const body = await readJson(request);
        const valid = safeEqual(body.username ?? "", username) & safeEqual(body.password ?? "", password);
        if (!valid) {
          guard.fail(address);
          await new Promise((resolve) => setTimeout(resolve, FAILED_LOGIN_DELAY_MS));
          throw new HttpError(401, "Wrong username or password.");
        }
        guard.succeed(address);
        const kind = body.kind === "dashboard" ? "dashboard" : "device";
        const name = cleanName(body.device, kind === "dashboard" ? "Web dashboard" : "Unnamed device");
        return sendJson(response, 200, { token: store.createToken(kind, name) });
      }

      if (!url.pathname.startsWith("/api/")) throw new HttpError(404, "Not found.");

      const token = bearerToken(request);
      const session = store.session(token);
      if (!session) throw new HttpError(401, "Not signed in. Connect this device again.");
      const by = session.name ?? "Unknown device";
      const route = `${request.method} ${url.pathname}`;

      switch (route) {
        case "POST /api/logout":
          store.revokeToken(token);
          return sendJson(response, 200, { ok: true });

        case "POST /api/sync": {
          const body = await readJson(request);
          if (!PLATFORMS.has(body.platform)) throw new HttpError(400, "Unknown platform.");
          const since = Number.isInteger(body.since) && body.since >= 0 ? body.since : 0;
          const changes = validateChanges(body.changes ?? []);
          store.touch(session, body.platform);
          const result = store.sync(session, body.platform, since, changes, body.clientTime);
          store.save();
          return sendJson(response, 200, result);
        }

        case "GET /api/events": {
          const platform = url.searchParams.get("platform") || "all";
          if (platform !== "all" && !PLATFORMS.has(platform)) throw new HttpError(400, "Unknown platform.");
          return openEventStream(store, request, response, platform);
        }

        case "GET /api/overview":
          store.touch(session);
          return sendJson(response, 200, {
            ...store.overview(session),
            startedAt,
            protocol: PROTOCOL_VERSION,
            backups: store.backupFiles()
          });

        case "GET /api/items": {
          const platform = url.searchParams.get("platform");
          if (!SPACES.has(platform)) throw new HttpError(400, "Unknown platform.");
          return sendJson(response, 200, { items: store.items(platform, url.searchParams.get("deleted") === "1") });
        }

        case "POST /api/items/delete": {
          const body = await readJson(request);
          requireEntry(body);
          store.deleteItem(body.platform, body.kind, body.id, by);
          return sendJson(response, 200, { ok: true });
        }

        case "POST /api/items/restore-version": {
          const body = await readJson(request);
          requireEntry(body);
          if (!Number.isInteger(body.index) || body.index < 0) throw new HttpError(400, "Invalid version.");
          store.restoreVersion(body.platform, body.kind, body.id, body.index, by);
          return sendJson(response, 200, { ok: true });
        }

        case "POST /api/conflicts/resolve": {
          const body = await readJson(request);
          requireEntry({ ...body, id: body.keepId });
          store.resolveConflict(body.platform, body.kind, body.keepId, by);
          return sendJson(response, 200, { ok: true });
        }

        case "POST /api/devices/revoke": {
          const body = await readJson(request);
          if (typeof body.id !== "string") throw new HttpError(400, "Invalid device.");
          store.revokeById(body.id);
          return sendJson(response, 200, { ok: true });
        }

        case "GET /api/backups":
          return sendJson(response, 200, { backups: store.backupFiles() });

        case "POST /api/backups/create":
          return sendJson(response, 200, { name: store.createBackup("manual"), backups: store.backupFiles() });

        case "GET /api/backups/download": {
          const name = url.searchParams.get("name");
          const backup = name ? store.readBackup(name) : store.snapshot();
          const json = JSON.stringify(backup, null, 2);
          response.writeHead(200, {
            "Content-Type": "application/json; charset=utf-8",
            "Content-Disposition": `attachment; filename="${name || `easyalias-sync-${nowIso().slice(0, 10)}.json`}"`,
            "Cache-Control": "no-store"
          });
          return response.end(json);
        }

        case "POST /api/backups/restore": {
          const body = await readJson(request);
          const backup = typeof body.name === "string" ? store.readBackup(body.name) : body.backup;
          store.restore(backup, by);
          return sendJson(response, 200, { ok: true, backups: store.backupFiles() });
        }

        default:
          throw new HttpError(404, "Not found.");
      }
    } catch (error) {
      const status = error instanceof HttpError ? error.status : 500;
      if (status === 500) console.error(error);
      if (!response.headersSent) sendJson(response, status, { error: status === 500 ? "Internal server error." : error.message });
    }
  });

  // Daily backup and clean-up of old deletions; once at start, then hourly.
  const maintain = () => {
    try {
      store.dailyBackup();
      const purged = store.purgeTombstones();
      if (purged) console.log(`Removed ${purged} deletion markers older than ${store.tombstoneDays} days.`);
    } catch (error) {
      console.error("Maintenance failed:", error);
    }
  };
  const maintenanceTimer = setInterval(maintain, MAINTENANCE_INTERVAL_MS);
  maintenanceTimer.unref();
  server.on("listening", maintain);
  server.on("close", () => clearInterval(maintenanceTimer));

  return { server, store, guard };
}

module.exports = { createServer, PROTOCOL_VERSION, LoginGuard, MAX_FAILED_LOGINS };

if (require.main === module) {
  const username = process.env.EASYALIAS_USERNAME || "";
  const password = process.env.EASYALIAS_PASSWORD || "";
  const port = Number(process.env.PORT || 8787);
  const dataDir = process.env.DATA_DIR || path.join(__dirname, "data");
  const backupKeep = Number(process.env.BACKUP_KEEP || 14);
  const tombstoneDays = Number(process.env.TOMBSTONE_DAYS || 90);
  const trustProxy = process.env.TRUST_PROXY === "1";

  if (!username || password.length < 8) {
    console.error("Set EASYALIAS_USERNAME and EASYALIAS_PASSWORD (at least 8 characters) before starting the server.");
    process.exit(1);
  }

  const { server, store } = createServer({ username, password, dataDir, backupKeep, tombstoneDays, trustProxy });
  server.listen(port, "0.0.0.0", () => {
    console.log(`EasyAlias Sync Server listening on port ${port} (data: ${dataDir})`);
  });
  for (const signal of ["SIGINT", "SIGTERM"]) {
    process.on(signal, () => {
      for (const listener of store.listeners) listener.response.end();
      server.close(() => process.exit(0));
    });
  }
}
