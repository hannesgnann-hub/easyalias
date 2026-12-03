// Optional sync with a self-hosted EasyAlias Sync Server (see sync_server/).
//
// Everything here stays invisible until "Sync" is switched on in Settings.
// Once connected, global entries sync automatically: after every change
// (debounced), when the app starts, as soon as the server reports a change
// from another device, and every few minutes as a fallback.

import { listen } from "@tauri-apps/api/event";
import { escapeHtml } from "./html";
import { invokeCommand, isTauriRuntime } from "./platform";
import { render } from "./render";
import { state } from "./state";
import type { SyncResult, SyncStatus } from "./types";

const DEBOUNCE_MS = 1500;
const INTERVAL_MS = 5 * 60 * 1000;

let debounceTimer: ReturnType<typeof setTimeout> | null = null;
let intervalTimer: ReturnType<typeof setInterval> | null = null;
let syncRunning = false;
let syncQueued = false;
let watching = false;
let remoteListener: Promise<unknown> | null = null;

// The backend keeps a live connection to the server and emits this event when
// another device changed something.
function startLiveUpdates() {
  if (!remoteListener) {
    remoteListener = listen("sync-remote-change", () => requestSync()).catch(() => null);
  }
  if (watching) return;
  watching = true;
  void invokeCommand("sync_watch").catch(() => {
    watching = false;
  });
}

export function syncEnabled() {
  return state.appSettings.syncEnabled;
}

export function syncConnected() {
  return isTauriRuntime() && state.appSettings.syncEnabled && Boolean(state.syncStatus?.connected);
}

// New entries are shared by default once sync is on: that is why it was turned on.
export function defaultGlobal() {
  return state.appSettings.syncEnabled;
}

export async function loadSyncStatus() {
  if (!isTauriRuntime()) return;
  try {
    state.syncStatus = await invokeCommand<SyncStatus>("sync_status");
  } catch (statusError) {
    state.syncError = String(statusError);
  }
  updateSyncSchedule();
  if (syncConnected()) void runSync(true);
}

// Background sync after any change to aliases or automations.
export function requestSync() {
  if (!syncConnected()) return;
  if (debounceTimer) clearTimeout(debounceTimer);
  debounceTimer = setTimeout(() => {
    debounceTimer = null;
    void runSync(true);
  }, DEBOUNCE_MS);
}

export function updateSyncSchedule() {
  if (syncConnected()) {
    startLiveUpdates();
    if (!intervalTimer) intervalTimer = setInterval(() => void runSync(true), INTERVAL_MS);
  } else {
    // The backend listener stops by itself once sync is off or disconnected.
    watching = false;
    if (intervalTimer) {
      clearInterval(intervalTimer);
      intervalTimer = null;
    }
  }
}

function applySyncResult(result: SyncResult) {
  state.appState = result.state;
  state.automations = result.automations;
  state.trashEntries = result.trash;
  state.automationTrashEntries = result.automationTrash;
  state.syncStatus = result.status;
}

// quiet: background runs only report problems in the Sync card, not as a banner.
export async function runSync(quiet: boolean) {
  if (!syncConnected()) return;
  if (syncRunning) {
    syncQueued = true;
    return;
  }
  syncRunning = true;
  state.syncBusy = true;
  if (!quiet) render();
  try {
    const result = await invokeCommand<SyncResult>("sync_now");
    applySyncResult(result);
    state.syncError = "";
    const conflictNote = result.conflicts.length
      ? ` Skipped ${result.conflicts.length} because an entry with the same name already exists here: ${result.conflicts.join(", ")}.`
      : "";
    if (!quiet) {
      state.notice = `Synced: ${result.sent} sent, ${result.received} received.${conflictNote}`;
    } else if (result.received > 0 || conflictNote) {
      state.notice = `Sync: ${result.received} ${result.received === 1 ? "change" : "changes"} from your other devices.${conflictNote}`;
    }
  } catch (syncError) {
    state.syncError = String(syncError);
    if (!quiet) state.error = `Sync failed: ${String(syncError)}`;
  } finally {
    syncRunning = false;
    state.syncBusy = false;
    render();
    if (syncQueued) {
      syncQueued = false;
      requestSync();
    }
  }
}

export async function connectSync() {
  const { url, port, username, password } = state.syncForm;
  const portNumber = port.trim() ? Number(port.trim()) : null;
  if (portNumber !== null && (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > 65535)) {
    state.syncError = "The port must be a number between 1 and 65535.";
    render();
    return;
  }
  state.syncBusy = true;
  state.syncError = "";
  render();
  try {
    state.syncStatus = await invokeCommand<SyncStatus>("sync_connect", {
      url,
      port: portNumber,
      username,
      password
    });
    state.syncForm = { ...state.syncForm, password: "" };
    watching = false; // new connection: restart the live listener
    updateSyncSchedule();
    state.syncBusy = false;
    await runSync(false);
  } catch (connectError) {
    state.syncError = String(connectError);
  } finally {
    state.syncBusy = false;
    render();
  }
}

export async function disconnectSync() {
  state.syncBusy = true;
  render();
  try {
    state.syncStatus = await invokeCommand<SyncStatus>("sync_disconnect");
    state.notice = "This device is no longer synced. Your aliases and automations stay here.";
  } catch (disconnectError) {
    state.syncError = String(disconnectError);
  } finally {
    state.syncBusy = false;
    updateSyncSchedule();
    render();
  }
}

// ----- UI pieces ---------------------------------------------------------------------

function formatSyncTime(value: string | null | undefined) {
  if (!value) return "not yet";
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

export function renderSyncCard() {
  const enabled = state.appSettings.syncEnabled;
  const status = state.syncStatus;
  const busy = state.syncBusy || state.settingsBusy;
  const onOff = `
    <div class="settings-segment" role="group" aria-label="Sync">
      <button type="button" class="settings-segment-option ${enabled ? "is-selected" : ""}" aria-pressed="${enabled}" data-settings-action="set-sync" data-value="on" ${busy ? "disabled" : ""}><span>On</span></button>
      <button type="button" class="settings-segment-option ${!enabled ? "is-selected" : ""}" aria-pressed="${!enabled}" data-settings-action="set-sync" data-value="off" ${busy ? "disabled" : ""}><span>Off</span></button>
    </div>`;

  let body = "";
  if (enabled && !isTauriRuntime()) {
    body = `<p class="sync-hint">Sync is available in the desktop app.</p>`;
  } else if (enabled && status?.connected) {
    body = `
      <p class="sync-status" data-announce="polite">Connected to <strong>${escapeHtml(status.serverUrl)}</strong> as <strong>${escapeHtml(status.username)}</strong>. Last sync: ${escapeHtml(formatSyncTime(status.lastSyncAt))}.</p>
      <div class="sync-actions">
        <button class="primary-button" type="button" data-sync-action="sync-now" ${busy ? "disabled" : ""}>${state.syncBusy ? "Syncing…" : "Sync now"}</button>
        <button class="ghost-button" type="button" data-sync-action="disconnect" ${busy ? "disabled" : ""}>Disconnect</button>
      </div>
      <p class="sync-hint">Entries set to <strong>All my Windows PCs</strong> or <strong>All devices</strong> sync automatically. Use <strong>All devices</strong> for commands that work on Mac, Linux and Windows, like git, docker or npm. Hotkeys and schedules stay on each PC.</p>`;
  } else if (enabled) {
    body = `
      <form class="sync-form" id="sync-form">
        <label>Server address
          <input name="sync-url" value="${escapeHtml(state.syncForm.url)}" placeholder="raspberrypi.local or 192.168.1.20" autocomplete="off" autocapitalize="off" spellcheck="false" />
        </label>
        <label>Port
          <input name="sync-port" value="${escapeHtml(state.syncForm.port)}" placeholder="8787" inputmode="numeric" autocomplete="off" />
        </label>
        <label>Username
          <input name="sync-username" value="${escapeHtml(state.syncForm.username)}" autocomplete="username" autocapitalize="off" spellcheck="false" />
        </label>
        <label>Password
          <input name="sync-password" type="password" value="${escapeHtml(state.syncForm.password)}" autocomplete="current-password" />
        </label>
        <div class="sync-actions">
          <button class="primary-button" type="submit" ${busy ? "disabled" : ""}>${state.syncBusy ? "Connecting…" : "Connect"}</button>
        </div>
      </form>
      <p class="sync-hint">Run the EasyAlias Sync Server on your home server (for example a Raspberry Pi) with Docker, then enter its address and login here. The password is only used to sign in and is not stored.</p>`;
  }

  return `
      <div class="settings-card sync-card">
        <div class="settings-card-head">
          <h2>Sync</h2>
          <p>Keep chosen aliases and automations the same on all your Windows PCs through your own sync server. Off: nothing changes and no sync controls appear.</p>
        </div>
        ${onOff}
        ${state.syncError && enabled ? `<p class="modal-error" data-announce="assertive">${escapeHtml(state.syncError)}</p>` : ""}
        ${body}
      </div>`;
}

export function bindSyncCard(root: HTMLElement) {
  const fields: [string, keyof typeof state.syncForm][] = [
    ["sync-url", "url"],
    ["sync-port", "port"],
    ["sync-username", "username"],
    ["sync-password", "password"]
  ];
  for (const [name, key] of fields) {
    root.querySelector<HTMLInputElement>(`input[name="${name}"]`)?.addEventListener("input", (event) => {
      state.syncForm = { ...state.syncForm, [key]: (event.target as HTMLInputElement).value };
    });
  }
  root.querySelector<HTMLFormElement>("#sync-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    void connectSync();
  });
  root.querySelector<HTMLElement>(".sync-card")?.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-sync-action]");
    if (!button) return;
    if (button.dataset.syncAction === "sync-now") void runSync(false);
    if (button.dataset.syncAction === "disconnect") void disconnectSync();
  });
}

// "This PC only" / "All my Windows PCs" / "All devices" choice for an alias or automation.
// "All devices" is for commands that work on every operating system (git,
// docker, npm …); the others stay with Windows PCs.
export function renderShareChoice(target: "create" | "edit" | "automation", global: boolean, everywhere: boolean) {
  if (!syncEnabled()) return "";
  const labelId = `share-choice-${target}`;
  const value = !global ? "local" : everywhere ? "everywhere" : "global";
  const option = (key: string, label: string) =>
    `<button type="button" class="settings-segment-option ${value === key ? "is-selected" : ""}" aria-pressed="${value === key}" data-share-target="${target}" data-value="${key}"><span>${label}</span></button>`;
  return `
    <div class="share-choice">
      <span class="share-choice-label" id="${labelId}">Sync</span>
      <div class="settings-segment" role="group" aria-labelledby="${labelId}">
        ${option("local", "This PC only")}
        ${option("global", "All my Windows PCs")}
        ${option("everywhere", "All devices")}
      </div>
    </div>`;
}

export function renderGlobalBadge(global: boolean | undefined, everywhere?: boolean) {
  if (!syncEnabled() || !global) return "";
  return everywhere
    ? `<span class="global-badge" title="Synced to all your devices: Mac, Linux and Windows">All devices</span>`
    : `<span class="global-badge" title="Synced to all your Windows PCs">All PCs</span>`;
}

// One delegated listener for every share choice, wherever it is rendered.
document.addEventListener("click", (event) => {
  const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-share-target]");
  if (!button) return;
  const global = button.dataset.value !== "local";
  const everywhere = button.dataset.value === "everywhere";
  const target = button.dataset.shareTarget;
  if (target === "create") state.form = { ...state.form, global, everywhere };
  if (target === "edit" && state.editForm) state.editForm = { ...state.editForm, global, everywhere };
  if (target === "automation" && state.automationEditor) state.automationEditor = { ...state.automationEditor, global, everywhere };
  render();
});

// Every successful change to aliases or automations triggers a background sync.
window.addEventListener("easyalias:data-changed", () => requestSync());
