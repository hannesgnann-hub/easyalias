// Profile export and import (Settings → Profile): everything in one file for a
// new computer or a complete backup. See src-tauri/src/profile.rs.

import { escapeHtml } from "./html";
import { invokeCommand, isTauriRuntime, nowIso } from "./platform";
import { loadState } from "./persistence";
import { render } from "./render";

export type ProfileSummary = {
  exportedAt: string;
  platform: string;
  samePlatform: boolean;
  aliasCount: number;
  automationCount: number;
  scheduleCount: number;
  hasSettings: boolean;
};

type ProfileExportResult = { file: string; summary: ProfileSummary };

type ProfileImportResult = {
  aliases: number;
  automations: number;
  schedules: number;
  replaced: number;
  settingsApplied: boolean;
  hotkeysCleared: string[];
};

const platformNames: Record<string, string> = { macos: "macOS", linux: "Linux", windows: "Windows" };

let review: { path: string; summary: ProfileSummary; applySettings: boolean } | null = null;
let busy = false;
let error = "";
// Shown in the card: the Settings view has no message banner of its own.
let success = "";

function plural(count: number, word: string) {
  return `${count} ${word}${count === 1 ? "" : "s"}`;
}

function contents(summary: ProfileSummary) {
  return [
    plural(summary.aliasCount, "alias").replace("aliass", "aliases"),
    plural(summary.automationCount, "automation"),
    plural(summary.scheduleCount, "schedule")
  ].join(", ");
}

async function exportProfile() {
  if (!isTauriRuntime()) {
    error = "Profiles can only be exported in the desktop app.";
    render();
    return;
  }
  error = "";
  success = "";
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const destination = await save({
      defaultPath: `EasyAlias-profile-${new Date().toISOString().slice(0, 10)}.json`,
      filters: [{ name: "EasyAlias Profile", extensions: ["json"] }]
    });
    if (typeof destination !== "string") return;
    busy = true;
    render();
    const result = await invokeCommand<ProfileExportResult>("export_profile", { destination, exportedAt: nowIso() });
    success = `Profile saved to ${result.file}: ${contents(result.summary)} and your settings.`;
  } catch (exportError) {
    error = String(exportError);
  }
  busy = false;
  render();
}

async function chooseProfile() {
  if (!isTauriRuntime()) {
    error = "Profiles can only be imported in the desktop app.";
    render();
    return;
  }
  error = "";
  success = "";
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ multiple: false, filters: [{ name: "EasyAlias Profile", extensions: ["json"] }] });
    if (typeof path !== "string") return;
    const summary = await invokeCommand<ProfileSummary>("inspect_profile", { path });
    review = { path, summary, applySettings: summary.hasSettings };
  } catch (inspectError) {
    error = String(inspectError);
  }
  render();
  document.querySelector<HTMLButtonElement>('[data-profile-action="import"]')?.focus();
}

async function importProfile() {
  if (!review || busy) return;
  busy = true;
  error = "";
  render();
  const { path, applySettings } = review;
  let message = "";
  try {
    const result = await invokeCommand<ProfileImportResult>("import_profile", { path, importedAt: nowIso(), applySettings });
    const parts = [
      `${plural(result.aliases, "alias").replace("aliass", "aliases")}, ${plural(result.automations, "automation")} and ${plural(result.schedules, "schedule")} imported`
    ];
    if (result.replaced) parts.push(`${result.replaced} with the same name replaced`);
    if (result.settingsApplied) parts.push("settings applied");
    message = `Profile imported: ${parts.join(", ")}.`;
    if (result.hotkeysCleared.length) {
      message += ` Hotkeys removed because they are already used here: ${result.hotkeysCleared.join(", ")}.`;
    }
    review = null;
  } catch (importError) {
    error = String(importError);
  }
  // Everything may have changed: aliases, automations, schedules, settings.
  await loadState();
  busy = false;
  if (message) success = message;
  render();
}

export function renderProfileCard() {
  let body: string;
  if (review) {
    const { summary } = review;
    const from = platformNames[summary.platform] ?? summary.platform;
    const date = new Date(summary.exportedAt);
    const when = Number.isNaN(date.getTime()) ? summary.exportedAt : date.toLocaleString();
    body = `
      <div class="profile-review" role="group" aria-labelledby="profile-review-title">
        <p id="profile-review-title" class="profile-review-title"><strong>${escapeHtml(contents(summary))}</strong> from ${escapeHtml(from)}, exported ${escapeHtml(when)}.</p>
        ${
          summary.samePlatform
            ? ""
            : `<p class="profile-warning">This profile comes from ${escapeHtml(from)}. Aliases and automation commands were written for that system and may not work here.</p>`
        }
        <p class="sync-hint">Entries with the same name are replaced. Everything else here stays.</p>
        ${
          summary.hasSettings
            ? `<label class="profile-check"><input type="checkbox" data-profile-settings ${review.applySettings ? "checked" : ""} ${busy ? "disabled" : ""} /> Also apply its settings (theme, accessibility, sunrise region)</label>`
            : ""
        }
        <div class="sync-actions">
          <button class="primary-button" type="button" data-profile-action="import" ${busy ? "disabled" : ""}>${busy ? "Importing…" : "Import profile"}</button>
          <button class="ghost-button" type="button" data-profile-action="cancel" ${busy ? "disabled" : ""}>Cancel</button>
        </div>
      </div>`;
  } else {
    body = `
      <div class="sync-actions">
        <button class="primary-button" type="button" data-profile-action="export" ${busy ? "disabled" : ""}>Export profile…</button>
        <button class="ghost-button" type="button" data-profile-action="choose" ${busy ? "disabled" : ""}>Import profile…</button>
      </div>`;
  }
  return `
      <div class="settings-card profile-card">
        <div class="settings-card-head">
          <h2>Profile</h2>
          <p>All your aliases, automations with their hotkeys, schedules and settings in one file. Use it to set up a new computer or keep a complete backup. Your sync login is not included.</p>
        </div>
        ${error ? `<p class="modal-error" data-announce="assertive">${escapeHtml(error)}</p>` : ""}
        ${success ? `<p class="profile-success" data-announce="polite">${escapeHtml(success)}</p>` : ""}
        ${body}
      </div>`;
}

export function bindProfileCard(root: HTMLElement) {
  const card = root.querySelector<HTMLElement>(".profile-card");
  if (!card) return;
  card.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-profile-action]");
    if (!button) return;
    const action = button.dataset.profileAction;
    if (action === "export") void exportProfile();
    if (action === "choose") void chooseProfile();
    if (action === "import") void importProfile();
    if (action === "cancel") {
      review = null;
      error = "";
      render();
      document.querySelector<HTMLButtonElement>('[data-profile-action="choose"]')?.focus();
    }
  });
  card.querySelector<HTMLInputElement>("input[data-profile-settings]")?.addEventListener("change", (event) => {
    if (review) review.applySettings = (event.target as HTMLInputElement).checked;
  });
}
