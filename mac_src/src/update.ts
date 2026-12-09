// "New update available": checks the latest GitHub release at startup and
// every 12 hours (Settings → Updates can switch that off) and offers the
// download for this computer. See src-tauri/src/update.rs.

import { escapeHtml } from "./html";
import { invokeCommand, isTauriRuntime } from "./platform";
import { render } from "./render";
import { state } from "./state";

export type UpdateInfo = {
  currentVersion: string;
  latestVersion: string;
  available: boolean;
  releaseUrl: string;
  downloadUrl: string;
  assetName: string | null;
  publishedAt: string | null;
};

const CHECK_INTERVAL_MS = 12 * 60 * 60 * 1000;
const DISMISSED_KEY = "easyalias-update-dismissed";
const INSTALL_HINT = "When the download is done, open the zip and drag EasyAlias into Applications to replace the old version.";

let info: UpdateInfo | null = null;
let currentVersion = "";
let checking = false;
let checkError = "";
let lastCheckedAt: Date | null = null;
let downloadStarted = false;
let timer: ReturnType<typeof setInterval> | null = null;

function dismissedVersion() {
  try {
    return localStorage.getItem(DISMISSED_KEY) ?? "";
  } catch {
    return "";
  }
}

function rememberDismissed(version: string) {
  try {
    localStorage.setItem(DISMISSED_KEY, version);
  } catch {
    // Not remembered: the banner simply comes back on the next start.
  }
}

async function openUrl(url: string) {
  if (!isTauriRuntime()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  try {
    const { openUrl: open } = await import("@tauri-apps/plugin-opener");
    await open(url);
  } catch (openError) {
    state.error = `Link could not be opened: ${String(openError)}`;
    render();
  }
}

// quiet: automatic checks never show errors; only "Check now" does.
export async function checkForUpdates(quiet = true) {
  if (!isTauriRuntime() || checking) return;
  checking = true;
  if (!quiet) {
    checkError = "";
    render();
  }
  try {
    if (!currentVersion) currentVersion = await invokeCommand<string>("app_version");
    info = await invokeCommand<UpdateInfo>("check_for_update");
    currentVersion = info.currentVersion;
    lastCheckedAt = new Date();
    checkError = "";
  } catch (error) {
    if (!quiet) checkError = String(error);
  } finally {
    checking = false;
    render();
  }
}

// Called once at startup, after the settings are loaded.
export function startUpdateChecks() {
  if (!isTauriRuntime()) return;
  void invokeCommand<string>("app_version").then((version) => {
    currentVersion = version;
    render();
  }).catch(() => {});
  if (timer) clearInterval(timer);
  timer = setInterval(() => {
    if (state.appSettings.checkUpdates) void checkForUpdates(true);
  }, CHECK_INTERVAL_MS);
  if (state.appSettings.checkUpdates) void checkForUpdates(true);
}

function updateWaiting() {
  return Boolean(info?.available);
}

export function renderUpdateBanner() {
  if (!info || !info.available || dismissedVersion() === info.latestVersion) return "";
  return `
      <div class="update-banner" role="region" aria-label="Update available">
        <div class="update-banner-text">
          <strong>EasyAlias ${escapeHtml(info.latestVersion)} is available.</strong>
          <span>${
            downloadStarted
              ? escapeHtml(INSTALL_HINT)
              : `You have ${escapeHtml(info.currentVersion)}.`
          }</span>
        </div>
        <div class="update-banner-actions">
          <button class="primary-button" type="button" data-update-action="download">${downloadStarted ? "Download again" : "Download update"}</button>
          <button class="ghost-button" type="button" data-update-action="notes">What's new</button>
          <button class="message-dismiss" type="button" title="Hide until the next version" aria-label="Hide until the next version" data-update-action="dismiss">×</button>
        </div>
      </div>`;
}

export function renderUpdateCard() {
  const enabled = state.appSettings.checkUpdates;
  const busy = state.settingsBusy;
  let status: string;
  if (checking) status = "Checking…";
  else if (checkError) status = "";
  else if (info?.available) status = `EasyAlias ${escapeHtml(info.latestVersion)} is available.`;
  else if (info) status = `You have the latest version.${lastCheckedAt ? ` Checked ${escapeHtml(lastCheckedAt.toLocaleTimeString())}.` : ""}`;
  else status = "";
  return `
      <div class="settings-card update-card">
        <div class="settings-card-head">
          <h2>Updates</h2>
          <p>EasyAlias ${escapeHtml(currentVersion || "")}. Checks GitHub for a new release when it starts and twice a day, and shows a note when one is available. Nothing is installed without you.</p>
        </div>
        <div class="settings-segment" role="group" aria-label="Check for updates automatically">
          <button type="button" class="settings-segment-option ${enabled ? "is-selected" : ""}" aria-pressed="${enabled}" data-settings-action="set-check-updates" data-value="on" ${busy ? "disabled" : ""}><span>On</span></button>
          <button type="button" class="settings-segment-option ${!enabled ? "is-selected" : ""}" aria-pressed="${!enabled}" data-settings-action="set-check-updates" data-value="off" ${busy ? "disabled" : ""}><span>Off</span></button>
        </div>
        ${checkError ? `<p class="modal-error" data-announce="assertive">${escapeHtml(checkError)}</p>` : ""}
        ${status ? `<p class="sync-status" data-announce="polite">${status}</p>` : ""}
        <div class="sync-actions">
          ${
            updateWaiting()
              ? `<button class="primary-button" type="button" data-update-action="download">Download ${escapeHtml(info?.latestVersion ?? "")}</button>
                 <button class="ghost-button" type="button" data-update-action="notes">What's new</button>`
              : `<button class="ghost-button" type="button" data-update-action="check" ${checking ? "disabled" : ""}>${checking ? "Checking…" : "Check now"}</button>`
          }
        </div>
        <p class="sync-hint">Installed with Homebrew? Run <code>brew upgrade --cask easyalias</code> instead.</p>
      </div>`;
}

// One delegated listener for the banner and the settings card.
document.addEventListener("click", (event) => {
  const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-update-action]");
  if (!button) return;
  const action = button.dataset.updateAction;
  if (action === "check") void checkForUpdates(false);
  if (!info) return;
  if (action === "download") {
    downloadStarted = true;
    void openUrl(info.downloadUrl);
    render();
  }
  if (action === "notes") void openUrl(info.releaseUrl);
  if (action === "dismiss") {
    rememberDismissed(info.latestVersion);
    render();
    document.querySelector<HTMLElement>("main, .app-shell")?.focus?.();
  }
});
