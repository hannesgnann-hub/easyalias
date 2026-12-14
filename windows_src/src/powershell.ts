// Settings → PowerShell: load aliases as PowerShell functions, so aliases
// like `cd` into a folder also work in PowerShell, not only in cmd.exe.
// See src-tauri/src/powershell.rs.

import { escapeHtml } from "./html";
import { invokeCommand, isTauriRuntime } from "./platform";
import { render } from "./render";

type PowerShellProfile = { label: string; path: string; installed: boolean; connected: boolean };

type PowerShellStatus = {
  connected: boolean;
  scriptFile: string;
  profileLine: string;
  profiles: PowerShellProfile[];
  executionPolicy: string | null;
};

const POLICY_FIX = "Set-ExecutionPolicy -Scope CurrentUser RemoteSigned";

let status: PowerShellStatus | null = null;
let requested = false;
let busy = false;
let error = "";
let success = "";

// Loaded once, the first time Settings is shown.
async function loadStatus() {
  requested = true;
  try {
    status = await invokeCommand<PowerShellStatus>("powershell_status");
  } catch (loadError) {
    error = String(loadError);
  }
  render();
}

async function setEnabled(enabled: boolean) {
  if (busy) return;
  busy = true;
  error = "";
  success = "";
  render();
  try {
    status = await invokeCommand<PowerShellStatus>("set_powershell_enabled", { enabled });
    success = enabled
      ? "PowerShell is connected. Open a new PowerShell window to use your aliases."
      : "PowerShell is disconnected. Your aliases still work in cmd.exe.";
  } catch (setError) {
    error = String(setError);
  }
  busy = false;
  render();
}

// Restricted (the Windows default) and AllSigned keep profiles from loading.
function policyBlocksProfiles(policy: string | null) {
  return policy === "Restricted" || policy === "AllSigned";
}

export function renderPowerShellCard() {
  if (!isTauriRuntime()) return "";
  if (!requested) void loadStatus();

  const connected = status?.connected ?? false;
  const profiles = (status?.profiles ?? []).filter((profile) => profile.installed);
  const blocked = connected && policyBlocksProfiles(status?.executionPolicy ?? null);

  return `
      <div class="settings-card powershell-card">
        <div class="settings-card-head">
          <h2>PowerShell</h2>
          <p>In cmd.exe your aliases work right away. PowerShell runs them in a separate cmd.exe, so an alias that changes the folder has no effect there. Connect PowerShell to load every alias as a PowerShell function instead.</p>
        </div>
        <div class="settings-segment" role="group" aria-label="PowerShell support">
          <button type="button" class="settings-segment-option ${connected ? "is-selected" : ""}" aria-pressed="${connected}" data-powershell-action="on" ${busy || !status ? "disabled" : ""}><span>Connected</span></button>
          <button type="button" class="settings-segment-option ${!connected ? "is-selected" : ""}" aria-pressed="${!connected}" data-powershell-action="off" ${busy || !status ? "disabled" : ""}><span>Off</span></button>
        </div>
        ${
          profiles.length
            ? `<ul class="powershell-profiles" aria-label="PowerShell profiles">
                ${profiles
                  .map(
                    (profile) =>
                      `<li><strong>${escapeHtml(profile.label)}</strong><span>${profile.connected ? "loads your aliases" : "not connected"}</span><code>${escapeHtml(profile.path)}</code></li>`
                  )
                  .join("")}
              </ul>`
            : ""
        }
        ${
          blocked
            ? `<div class="powershell-policy" data-announce="polite">
                <p><strong>PowerShell does not run profile scripts yet</strong> (execution policy: ${escapeHtml(status!.executionPolicy ?? "")}). Run this once in PowerShell to allow scripts you created yourself:</p>
                <code>${POLICY_FIX}</code>
                <button class="ghost-button" type="button" data-powershell-action="copy-policy">Copy command</button>
              </div>`
            : ""
        }
        ${error ? `<p class="modal-error" data-announce="assertive">${escapeHtml(error)}</p>` : ""}
        ${success ? `<p class="profile-success" data-announce="polite">${escapeHtml(success)}</p>` : ""}
        ${status ? `<p class="sync-hint">Functions are written to <code>${escapeHtml(status.scriptFile)}</code> on every change. Built-in PowerShell aliases with the same name, like <code>gp</code>, are replaced by yours.</p>` : ""}
      </div>`;
}

export function bindPowerShellCard(root: HTMLElement) {
  const card = root.querySelector<HTMLElement>(".powershell-card");
  if (!card) return;
  card.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-powershell-action]");
    if (!button || button.disabled) return;
    const action = button.dataset.powershellAction;
    if (action === "on" && !status?.connected) void setEnabled(true);
    if (action === "off" && status?.connected) void setEnabled(false);
    if (action === "copy-policy") {
      void navigator.clipboard
        ?.writeText(POLICY_FIX)
        .then(() => {
          button.textContent = "Copied";
        })
        .catch(() => undefined);
    }
  });
}
