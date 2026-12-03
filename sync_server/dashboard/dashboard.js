// EasyAlias Sync dashboard. Plain JavaScript, no dependencies.
// All data from the server is inserted with textContent, never as HTML,
// because alias names and commands come from the user's devices.

"use strict";

const PLATFORMS = [
  ["macos", "macOS"],
  ["linux", "Linux"],
  ["windows", "Windows"],
  // Entries the apps mark "All devices": synced to every operating system.
  ["shared", "All devices"]
];
const REFRESH_MS = 30000;
// Devices whose clock is off by more than this get a note (the server corrects it).
const CLOCK_WARNING_MS = 60000;
const TOKEN_KEY = "easyalias-sync-token";

const state = {
  token: readToken(),
  overview: null,
  items: [],
  platform: "macos",
  view: "active",
  // Opened "History" sections survive live refreshes.
  openHistory: new Set(),
  kind: "all",
  query: "",
  online: true
};

const $ = (id) => document.getElementById(id);

function readToken() {
  try {
    return sessionStorage.getItem(TOKEN_KEY) || "";
  } catch {
    return "";
  }
}

function storeToken(token) {
  state.token = token;
  try {
    if (token) sessionStorage.setItem(TOKEN_KEY, token);
    else sessionStorage.removeItem(TOKEN_KEY);
  } catch {
    // Private mode: the session simply ends with the tab.
  }
}

function el(tag, options = {}, children = []) {
  const node = document.createElement(tag);
  if (options.className) node.className = options.className;
  if (options.text !== undefined) node.textContent = options.text;
  for (const [name, value] of Object.entries(options.attrs || {})) node.setAttribute(name, value);
  for (const child of children) if (child) node.append(child);
  return node;
}

function announce(text) {
  $("live").textContent = "";
  setTimeout(() => ($("live").textContent = text), 50);
}

function relativeTime(value) {
  if (!value) return "never";
  const date = new Date(value);
  const seconds = Math.round((Date.now() - date.getTime()) / 1000);
  if (Number.isNaN(seconds)) return value;
  if (seconds < 45) return "just now";
  if (seconds < 3600) return plural(Math.round(seconds / 60), "minute") + " ago";
  if (seconds < 86400) return plural(Math.round(seconds / 3600), "hour") + " ago";
  if (seconds < 604800) return plural(Math.round(seconds / 86400), "day") + " ago";
  return date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

function plural(count, word) {
  return `${count} ${word}${count === 1 ? "" : "s"}`;
}

function absoluteTime(value) {
  return value ? new Date(value).toLocaleString() : "";
}

function platformLabel(id) {
  return PLATFORMS.find(([key]) => key === id)?.[1] ?? "Unknown";
}

// ----- api -----------------------------------------------------------------------

async function api(path, options = {}) {
  const response = await fetch(path, {
    method: options.body ? "POST" : "GET",
    headers: {
      "Content-Type": "application/json",
      ...(state.token ? { Authorization: `Bearer ${state.token}` } : {})
    },
    body: options.body ? JSON.stringify(options.body) : undefined
  });
  const body = await response.json().catch(() => ({}));
  if (response.status === 401 && path !== "/api/login") {
    signedOut("Your session ended. Please sign in again.");
    throw new Error("signed out");
  }
  if (!response.ok) throw new Error(body.error || `HTTP ${response.status}`);
  return body;
}

// Downloads go through fetch so the token stays in a header, never in a URL.
async function download(path, fallbackName) {
  const response = await fetch(path, { headers: { Authorization: `Bearer ${state.token}` } });
  if (response.status === 401) {
    signedOut("Your session ended. Please sign in again.");
    throw new Error("signed out");
  }
  if (!response.ok) {
    const body = await response.json().catch(() => ({}));
    throw new Error(body.error || `HTTP ${response.status}`);
  }
  const name = /filename="([^"]+)"/.exec(response.headers.get("Content-Disposition") || "")?.[1] || fallbackName;
  const url = URL.createObjectURL(await response.blob());
  const link = el("a", { attrs: { href: url, download: name } });
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

// ----- views ---------------------------------------------------------------------

function showLogin(message) {
  $("app-view").hidden = true;
  $("login-view").hidden = false;
  const error = $("login-error");
  error.hidden = !message;
  error.textContent = message || "";
  $("login-form").elements.username.focus();
}

function showApp() {
  $("login-view").hidden = true;
  $("app-view").hidden = false;
}

function signedOut(message) {
  stopLive();
  storeToken("");
  state.overview = null;
  showLogin(message);
}

function setOnline(online) {
  state.online = online;
  $("status-pill").classList.toggle("offline", !online);
  $("status-text").textContent = online ? "Online" : "Not reachable";
}

function renderStats() {
  const overview = state.overview;
  let aliases = 0;
  let automations = 0;
  let last = null;
  for (const [platform] of PLATFORMS) {
    const stats = overview.platforms[platform];
    aliases += stats.aliases;
    automations += stats.automations;
    if (stats.lastChangeAt && (!last || stats.lastChangeAt > last)) last = stats.lastChangeAt;
  }
  const devices = overview.devices.filter((device) => device.kind === "device").length;
  $("stat-aliases").textContent = String(aliases);
  $("stat-automations").textContent = String(automations);
  $("stat-devices").textContent = String(devices);
  $("stat-last").textContent = relativeTime(last);
  $("stat-last").title = absoluteTime(last);
  $("server-line").textContent = `${location.host} · revision ${overview.revision}`;
  $("footer-info").textContent = `Running since ${absoluteTime(overview.startedAt)} · ${(overview.dataBytes / 1024).toFixed(1)} KB stored · removed entries are kept ${overview.tombstoneDays} days`;
}

function renderTabs() {
  const tabs = $("platform-tabs");
  tabs.replaceChildren(
    ...PLATFORMS.map(([id, label]) => {
      const stats = state.overview.platforms[id];
      const selected = id === state.platform;
      const button = el("button", {
        attrs: {
          type: "button",
          role: "tab",
          "aria-selected": String(selected),
          tabindex: selected ? "0" : "-1",
          "data-platform": id
        }
      }, [document.createTextNode(label), el("span", { className: "tab-count", text: String(stats.aliases + stats.automations) })]);
      return button;
    })
  );
}

function commandFor(item) {
  const data = item.data || {};
  if (item.kind === "alias") return data.commandPreview || data.customCommand || "";
  const steps = Array.isArray(data.steps) ? data.steps : [];
  return steps.map((step) => (step.kind === "wait" ? `wait ${step.seconds}s` : step.command)).join("\n");
}

function lastLiveVersion(item) {
  return (item.history || []).findIndex((version) => !version.deleted && version.data);
}

function renderHistory(item) {
  const history = item.history || [];
  if (!history.length) return null;
  const key = `${state.platform}:${item.kind}:${item.id}`;
  const details = el("details", { className: "history", attrs: { "data-history": key } }, [
    el("summary", { text: `History · ${plural(history.length, "earlier version")}` })
  ]);
  const list = el("ol", { className: "history-list" });
  history.forEach((version, index) => {
    const by = version.by ? ` by ${version.by}` : "";
    const when = el("span", {
      className: "history-meta",
      text: `${version.deleted ? "Removed" : "Version"} from ${relativeTime(version.updatedAt)}${by}`,
      attrs: { title: absoluteTime(version.updatedAt) }
    });
    const row = el("li", { className: "history-item" }, [
      el("div", {}, [
        when,
        version.deleted ? null : el("code", { className: "entry-command", text: commandFor({ kind: item.kind, data: version.data }) })
      ])
    ]);
    if (!version.deleted && version.data) {
      row.append(el("button", {
        className: "button",
        text: "Restore",
        attrs: {
          type: "button",
          "data-restore-version": `${index}`,
          "data-entry": `${item.kind}:${item.id}`,
          "aria-label": `Restore the version of ${item.name || item.id} from ${relativeTime(version.updatedAt)}`
        }
      }));
    }
    list.append(row);
  });
  details.append(list);
  if (state.openHistory.has(key)) details.open = true;
  return details;
}

function renderEntries() {
  const query = state.query.trim().toLowerCase();
  const items = state.items.filter((item) => {
    if (state.kind !== "all" && item.kind !== state.kind) return false;
    if (!query) return true;
    const data = item.data || item.history?.[lastLiveVersion(item)]?.data || {};
    return `${item.name ?? ""}\n${commandFor({ kind: item.kind, data })}\n${data.group ?? ""}`.toLowerCase().includes(query);
  });

  $("entry-list").replaceChildren(
    ...items.map((item) => {
      if (item.deleted) return renderRemovedEntry(item);
      const data = item.data || {};
      const meta = [];
      if (item.kind === "automation") {
        const steps = Array.isArray(data.steps) ? data.steps.length : 0;
        meta.push(plural(steps, "step"));
        if (data.path) meta.push(data.path);
        if (data.group) meta.push(`group ${data.group}`);
      }
      meta.push(`updated ${relativeTime(item.updatedAt)}${item.by ? ` by ${item.by}` : ""}`);
      const name = data.name || item.id;
      const remove = el("button", {
        className: "button danger",
        text: "Remove",
        attrs: { type: "button", "data-remove": `${item.kind}:${item.id}`, "aria-label": `Remove ${name} from all devices` }
      });
      return el("li", { className: "entry" }, [
        el("span", { className: `kind ${item.kind}`, text: item.kind === "alias" ? "Alias" : "Automation" }),
        el("div", {}, [
          el("div", { className: "entry-name" }, [
            el("span", { text: name }),
            el("span", { className: "entry-meta", text: meta.join(" · "), attrs: { title: absoluteTime(item.updatedAt) } })
          ]),
          el("code", { className: "entry-command", text: commandFor(item) }),
          renderHistory(item)
        ]),
        remove
      ]);
    })
  );

  const empty = $("entry-empty");
  empty.hidden = items.length > 0;
  if (!items.length) {
    if (state.items.length) empty.textContent = "Nothing matches your search.";
    else if (state.view === "removed") {
      empty.textContent = `Nothing was removed on ${platformLabel(state.platform)} in the last ${state.overview?.tombstoneDays ?? 90} days.`;
    } else {
      empty.textContent = state.platform === "shared"
        ? "No entries for all devices yet. In EasyAlias, set an alias or automation to “All devices”."
        : `No synced entries for ${platformLabel(state.platform)} yet. In EasyAlias, switch an alias or automation to “All my Macs” or “All my PCs”.`;
    }
  }
}

function renderRemovedEntry(item) {
  const index = lastLiveVersion(item);
  const before = index >= 0 ? item.history[index] : null;
  const name = item.name || before?.data?.name || item.id;
  const meta = `removed ${relativeTime(item.updatedAt)}${item.by ? ` by ${item.by}` : ""}`;
  const restore = before
    ? el("button", {
        className: "button",
        text: "Restore",
        attrs: {
          type: "button",
          "data-restore-version": `${index}`,
          "data-entry": `${item.kind}:${item.id}`,
          "aria-label": `Restore ${name} on all devices`
        }
      })
    : null;
  return el("li", { className: "entry removed" }, [
    el("span", { className: `kind ${item.kind}`, text: item.kind === "alias" ? "Alias" : "Automation" }),
    el("div", {}, [
      el("div", { className: "entry-name" }, [
        el("span", { text: name }),
        el("span", { className: "entry-meta", text: meta, attrs: { title: absoluteTime(item.updatedAt) } })
      ]),
      before ? el("code", { className: "entry-command", text: commandFor({ kind: item.kind, data: before.data }) }) : null
    ]),
    restore
  ]);
}

function renderConflicts() {
  const conflicts = state.overview.conflicts || [];
  $("conflicts-panel").hidden = conflicts.length === 0;
  $("conflict-list").replaceChildren(
    ...conflicts.map((conflict) => {
      const kind = conflict.kind === "alias" ? "Alias" : "Automation";
      const options = el("ul", { className: "conflict-options" });
      for (const entry of conflict.entries) {
        const where = entry.space === "shared" ? " · for all devices" : entry.space ? ` · ${platformLabel(entry.space)} only` : "";
        const by = `${where}${entry.by ? ` · from ${entry.by}` : ""}`;
        options.append(el("li", { className: "conflict-option" }, [
          el("div", {}, [
            el("code", { className: "entry-command", text: commandFor({ kind: conflict.kind, data: entry.data }) }),
            el("span", { className: "entry-meta", text: `Changed ${relativeTime(entry.updatedAt)}${by}`, attrs: { title: absoluteTime(entry.updatedAt) } })
          ]),
          el("button", {
            className: "button primary",
            text: "Keep this one",
            attrs: {
              type: "button",
              "data-keep": entry.id,
              "data-conflict": `${conflict.platform}:${conflict.kind}`,
              "aria-label": `Keep this version of ${conflict.name}${by}`
            }
          })
        ]));
      }
      return el("li", { className: "conflict" }, [
        el("div", { className: "conflict-head" }, [
          el("strong", { text: conflict.name }),
          el("span", { className: "badge", text: `${kind} · ${platformLabel(conflict.platform)}` })
        ]),
        options
      ]);
    })
  );
}

function renderBackups() {
  const backups = state.overview.backups || [];
  $("backup-list").replaceChildren(
    ...backups.map((backup) => {
      const label = /-before-restore\.json$/.test(backup.name)
        ? "Before a restore"
        : /-manual\.json$/.test(backup.name)
          ? "Manual"
          : "Daily";
      return el("li", { className: "backup" }, [
        el("div", {}, [
          el("span", { className: "device-name", text: new Date(backup.createdAt).toLocaleString() }),
          el("span", { className: "device-meta", text: `${label} · ${(backup.bytes / 1024).toFixed(1)} KB` })
        ]),
        el("div", { className: "backup-buttons" }, [
          el("button", { className: "button", text: "Download", attrs: { type: "button", "data-backup-download": backup.name, "aria-label": `Download backup from ${new Date(backup.createdAt).toLocaleString()}` } }),
          el("button", { className: "button danger", text: "Restore", attrs: { type: "button", "data-backup-restore": backup.name, "aria-label": `Restore backup from ${new Date(backup.createdAt).toLocaleString()}` } })
        ])
      ]);
    })
  );
  if (!backups.length) $("backup-list").append(el("li", { className: "device-meta", text: "No backups yet." }));
}

function renderDevices() {
  const devices = [...state.overview.devices].sort((left, right) => (right.lastSeenAt > left.lastSeenAt ? 1 : -1));
  $("device-list").replaceChildren(
    ...devices.map((device) => {
      const name = el("span", { className: "device-name", text: device.name });
      if (device.current) name.append(el("span", { className: "badge current", text: "This browser" }));
      else if (device.kind === "dashboard") name.append(el("span", { className: "badge", text: "Dashboard" }));
      else if (device.platform) name.append(el("span", { className: "badge", text: platformLabel(device.platform) }));
      const meta = el("span", {
        className: "device-meta",
        text: `Last seen ${relativeTime(device.lastSeenAt)} · signed in ${relativeTime(device.createdAt)}`
      });
      const offset = device.clockOffsetMs || 0;
      const clock = Math.abs(offset) > CLOCK_WARNING_MS
        ? el("span", {
            className: "device-warning",
            text: `Clock is ${formatOffset(offset)} ${offset > 0 ? "ahead" : "behind"}. Its changes are corrected automatically; set the time to automatic on that device.`
          })
        : null;
      const signOut = el("button", {
        className: "button danger",
        text: device.current ? "Sign out" : "Revoke",
        attrs: {
          type: "button",
          "data-revoke": device.id,
          "aria-label": device.current ? "Sign out of the dashboard" : `Sign out ${device.name}`
        }
      });
      return el("li", { className: "device" }, [name, signOut, meta, clock]);
    })
  );
  if (!devices.length) $("device-list").append(el("li", { className: "device-meta", text: "No devices signed in." }));
}

function formatOffset(ms) {
  const minutes = Math.round(Math.abs(ms) / 60000);
  if (minutes < 60) return plural(Math.max(1, minutes), "minute");
  const hours = Math.round(minutes / 60);
  if (hours < 48) return plural(hours, "hour");
  return plural(Math.round(hours / 24), "day");
}

function renderActivity() {
  const recent = state.overview.recent;
  $("activity-list").replaceChildren(
    ...recent.map((change) => {
      const verb = change.deleted ? "removed" : "updated";
      return el("li", { className: `activity ${change.deleted ? "removed" : ""}` }, [
        el("div", {}, [
          el("strong", { text: change.name || "Unnamed" }),
          document.createTextNode(` ${change.kind} ${verb}`),
          el("span", { text: `${platformLabel(change.platform)} · ${relativeTime(change.updatedAt)}${change.by ? ` · ${change.by}` : ""}`, attrs: { title: absoluteTime(change.updatedAt) } })
        ])
      ]);
    })
  );
  if (!recent.length) $("activity-list").append(el("li", { className: "device-meta", text: "Nothing synced yet." }));
}

function renderAll() {
  if (!state.overview) return;
  renderStats();
  renderConflicts();
  renderTabs();
  renderEntries();
  renderDevices();
  renderBackups();
  renderActivity();
}

// ----- data ----------------------------------------------------------------------

async function refresh({ quiet = false } = {}) {
  try {
    const [overview, items] = await Promise.all([
      api("/api/overview"),
      api(itemsPath())
    ]);
    state.overview = overview;
    state.items = items.items;
    setOnline(true);
    showApp();
    renderAll();
    startLive();
    if (!quiet) announce("Dashboard updated.");
  } catch (error) {
    if (error.message === "signed out") return;
    setOnline(false);
    if (!quiet) announce(`Could not load data: ${error.message}`);
  }
}

function itemsPath() {
  return `/api/items?platform=${encodeURIComponent(state.platform)}${state.view === "removed" ? "&deleted=1" : ""}`;
}

async function loadPlatform(platform) {
  state.platform = platform;
  renderTabs();
  try {
    state.items = (await api(itemsPath())).items;
    renderEntries();
  } catch (error) {
    if (error.message !== "signed out") announce(`Could not load entries: ${error.message}`);
  }
}

// ----- events --------------------------------------------------------------------

$("login-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.currentTarget;
  const button = form.querySelector("button");
  button.disabled = true;
  try {
    const { token } = await api("/api/login", {
      body: {
        username: form.elements.username.value,
        password: form.elements.password.value,
        kind: "dashboard",
        device: "Web dashboard"
      }
    });
    form.elements.password.value = "";
    storeToken(token);
    await refresh();
    $("refresh-button").focus();
  } catch (error) {
    showLogin(error.message);
  } finally {
    button.disabled = false;
  }
});

$("logout-button").addEventListener("click", async () => {
  try {
    await api("/api/logout", { body: {} });
  } catch {
    // Signed out locally either way.
  }
  signedOut("");
});

$("refresh-button").addEventListener("click", () => refresh());

$("platform-tabs").addEventListener("click", (event) => {
  const button = event.target.closest("button[data-platform]");
  if (button) loadPlatform(button.dataset.platform);
});

$("platform-tabs").addEventListener("keydown", (event) => {
  if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
  const index = PLATFORMS.findIndex(([id]) => id === state.platform);
  const next = PLATFORMS[(index + (event.key === "ArrowRight" ? 1 : PLATFORMS.length - 1)) % PLATFORMS.length][0];
  event.preventDefault();
  loadPlatform(next).then(() => $("platform-tabs").querySelector(`[data-platform="${next}"]`)?.focus());
});

$("kind-filter").addEventListener("click", (event) => {
  const button = event.target.closest("button[data-kind]");
  if (!button) return;
  state.kind = button.dataset.kind;
  for (const option of $("kind-filter").querySelectorAll("button")) {
    option.setAttribute("aria-pressed", String(option === button));
  }
  renderEntries();
});

$("view-switch").addEventListener("click", (event) => {
  const button = event.target.closest("button[data-view]");
  if (!button || button.dataset.view === state.view) return;
  state.view = button.dataset.view;
  for (const option of $("view-switch").querySelectorAll("button")) {
    option.setAttribute("aria-pressed", String(option === button));
  }
  loadPlatform(state.platform);
});

$("search").addEventListener("input", (event) => {
  state.query = event.target.value;
  renderEntries();
});

// "toggle" does not bubble, so listen in the capture phase.
$("entry-list").addEventListener("toggle", (event) => {
  const key = event.target.dataset?.history;
  if (!key) return;
  if (event.target.open) state.openHistory.add(key);
  else state.openHistory.delete(key);
}, true);

$("entry-list").addEventListener("click", async (event) => {
  const restore = event.target.closest("button[data-restore-version]");
  if (restore) {
    const [kind, ...rest] = restore.dataset.entry.split(":");
    const id = rest.join(":");
    const item = state.items.find((entry) => entry.kind === kind && entry.id === id);
    const name = item?.name || id;
    restore.disabled = true;
    try {
      await api("/api/items/restore-version", { body: { platform: state.platform, kind, id, index: Number(restore.dataset.restoreVersion) } });
      announce(`${name} restored. Your devices pick it up right away.`);
      await refresh({ quiet: true });
    } catch (error) {
      restore.disabled = false;
      if (error.message !== "signed out") announce(`Could not restore ${name}: ${error.message}`);
    }
    return;
  }
  const button = event.target.closest("button[data-remove]");
  if (!button) return;
  const [kind, ...rest] = button.dataset.remove.split(":");
  const id = rest.join(":");
  const item = state.items.find((entry) => entry.kind === kind && entry.id === id);
  const name = item?.data?.name || id;
  if (!confirm(`Remove “${name}” from all devices? It moves to the Trash in EasyAlias on each device at their next sync.`)) return;
  try {
    await api("/api/items/delete", { body: { platform: state.platform, kind, id } });
    announce(`${name} removed.`);
    await refresh({ quiet: true });
  } catch (error) {
    if (error.message !== "signed out") announce(`Could not remove ${name}: ${error.message}`);
  }
});

$("device-list").addEventListener("click", async (event) => {
  const button = event.target.closest("button[data-revoke]");
  if (!button) return;
  const device = state.overview.devices.find((entry) => entry.id === button.dataset.revoke);
  if (!device) return;
  if (device.current) {
    $("logout-button").click();
    return;
  }
  if (!confirm(`Sign out “${device.name}”? It stops syncing until you connect it again in EasyAlias.`)) return;
  try {
    await api("/api/devices/revoke", { body: { id: device.id } });
    announce(`${device.name} signed out.`);
    await refresh({ quiet: true });
  } catch (error) {
    if (error.message !== "signed out") announce(`Could not sign out ${device.name}: ${error.message}`);
  }
});

$("conflict-list").addEventListener("click", async (event) => {
  const button = event.target.closest("button[data-keep]");
  if (!button) return;
  const [platform, kind] = button.dataset.conflict.split(":");
  const conflict = state.overview.conflicts.find((entry) => entry.platform === platform && entry.kind === kind && entry.entries.some((option) => option.id === button.dataset.keep));
  const name = conflict?.name || "this entry";
  if (!confirm(`Keep this version of “${name}”? The other ${conflict && conflict.entries.length > 2 ? "versions move" : "version moves"} to the Trash on every device.`)) return;
  try {
    await api("/api/conflicts/resolve", { body: { platform, kind, keepId: button.dataset.keep } });
    announce(`Conflict for ${name} resolved.`);
    await refresh({ quiet: true });
  } catch (error) {
    if (error.message !== "signed out") announce(`Could not resolve the conflict: ${error.message}`);
  }
});

$("backup-create").addEventListener("click", async (event) => {
  const button = event.currentTarget;
  button.disabled = true;
  try {
    await api("/api/backups/create", { body: {} });
    announce("Backup created.");
    await refresh({ quiet: true });
  } catch (error) {
    if (error.message !== "signed out") announce(`Could not create a backup: ${error.message}`);
  } finally {
    button.disabled = false;
  }
});

$("backup-download-current").addEventListener("click", () => {
  download("/api/backups/download", "easyalias-sync.json").catch((error) => {
    if (error.message !== "signed out") announce(`Could not download: ${error.message}`);
  });
});

async function restoreBackup(body, label) {
  if (!confirm(`Restore ${label}? Every device gets exactly these entries; anything newer moves to the Trash. A backup of the current state is made first.`)) return;
  try {
    await api("/api/backups/restore", { body });
    announce("Backup restored. Your devices pick it up right away.");
    await refresh({ quiet: true });
  } catch (error) {
    if (error.message !== "signed out") announce(`Could not restore: ${error.message}`);
  }
}

$("backup-list").addEventListener("click", (event) => {
  const downloadButton = event.target.closest("button[data-backup-download]");
  if (downloadButton) {
    download(`/api/backups/download?name=${encodeURIComponent(downloadButton.dataset.backupDownload)}`, downloadButton.dataset.backupDownload).catch((error) => {
      if (error.message !== "signed out") announce(`Could not download: ${error.message}`);
    });
    return;
  }
  const restoreButton = event.target.closest("button[data-backup-restore]");
  if (restoreButton) {
    const backup = state.overview.backups.find((entry) => entry.name === restoreButton.dataset.backupRestore);
    restoreBackup({ name: restoreButton.dataset.backupRestore }, `the backup from ${backup ? new Date(backup.createdAt).toLocaleString() : "this date"}`);
  }
});

$("backup-file").addEventListener("change", async (event) => {
  const input = event.currentTarget;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  let backup;
  try {
    backup = JSON.parse(await file.text());
  } catch {
    announce("This file is not an EasyAlias Sync backup.");
    alertBox("This file is not an EasyAlias Sync backup.");
    return;
  }
  restoreBackup({ backup }, `“${file.name}”`);
});

function alertBox(message) {
  const hint = $("backup-hint");
  hint.textContent = message;
  hint.classList.add("error-text");
  setTimeout(() => {
    hint.classList.remove("error-text");
    renderBackupHint();
  }, 6000);
}

function renderBackupHint() {
  $("backup-hint").textContent = "The server makes a backup every day and keeps the newest ones.";
}

// ----- live updates -------------------------------------------------------------
// Fetch instead of EventSource, so the token can go in a header.

let liveController = null;
let liveRefreshTimer = null;

async function startLive() {
  if (liveController || !state.token) return;
  const controller = new AbortController();
  liveController = controller;
  try {
    const response = await fetch("/api/events?platform=all", {
      headers: { Authorization: `Bearer ${state.token}` },
      signal: controller.signal
    });
    if (response.status === 401) {
      signedOut("Your session ended. Please sign in again.");
      return;
    }
    if (!response.ok || !response.body) throw new Error(`HTTP ${response.status}`);
    setOnline(true);
    const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
    let buffer = "";
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += value;
      let end;
      while ((end = buffer.indexOf("\n\n")) >= 0) {
        const block = buffer.slice(0, end);
        buffer = buffer.slice(end + 2);
        if (/^event: change$/m.test(block)) scheduleLiveRefresh();
      }
    }
  } catch {
    // Server restarted or network gone: try again below.
  } finally {
    if (liveController === controller) liveController = null;
  }
  if (state.token && !controller.signal.aborted) setTimeout(startLive, 5000);
}

function stopLive() {
  liveController?.abort();
  liveController = null;
}

function scheduleLiveRefresh() {
  clearTimeout(liveRefreshTimer);
  liveRefreshTimer = setTimeout(() => refresh({ quiet: true }), 300);
}

// Fallback in case the live connection is blocked by a proxy.
setInterval(() => {
  if (state.token && !document.hidden) refresh({ quiet: true });
}, REFRESH_MS);

if (state.token) {
  showApp();
  refresh({ quiet: true }).then(() => {
    if (!state.overview && state.token) showLogin(state.online ? "" : "The sync server is not reachable right now.");
  });
} else {
  showLogin("");
}
