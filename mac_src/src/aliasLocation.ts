// Settings → Alias file: where the generated alias file lives. Dotfile users
// can move it, for example to ~/.config/zsh/aliases/easyalias.zsh.
// See src-tauri/src/alias_location.rs.

import { escapeHtml } from "./html";
import { invokeCommand, isTauriRuntime } from "./platform";
import { render } from "./render";
import { state } from "./state";
import type { AppState } from "./types";

const DEFAULT_FILE = "~/.easyalias/aliases.zsh";
const EXAMPLE_FILE = "~/.config/zsh/aliases/easyalias.zsh";

let draft: string | null = null;
let busy = false;
let error = "";
let success = "";

async function moveTo(path: string) {
  if (busy) return;
  busy = true;
  error = "";
  success = "";
  render();
  try {
    state.appState = await invokeCommand<AppState>("set_alias_file_location", { path });
    draft = null;
    success = `Alias file is now ${state.appState.aliasesFile}. Open a new terminal to use it.`;
  } catch (moveError) {
    error = String(moveError);
  }
  busy = false;
  render();
}

export function renderAliasFileCard() {
  if (!isTauriRuntime()) return "";
  const current = state.appState.aliasesFile;
  const isDefault = current === DEFAULT_FILE;
  const value = draft ?? (isDefault ? "" : current);
  return `
      <div class="settings-card alias-file-card">
        <div class="settings-card-head">
          <h2>Alias file</h2>
          <p>Where EasyAlias writes your aliases for the shell. Keep the default, or put it into your dotfiles. If your dotfiles already load that file, EasyAlias adds no source line of its own.</p>
        </div>
        <p class="sync-status">Now: <strong>${escapeHtml(current)}</strong></p>
        <form class="alias-file-form" id="alias-file-form">
          <label for="alias-file-input" class="visually-hidden">New location of the alias file</label>
          <input id="alias-file-input" name="alias-file" value="${escapeHtml(value)}" placeholder="${escapeHtml(EXAMPLE_FILE)}" autocomplete="off" autocapitalize="off" spellcheck="false" ${busy ? "disabled" : ""} />
          <button class="primary-button" type="submit" ${busy ? "disabled" : ""}>${busy ? "Moving…" : "Move file"}</button>
          ${isDefault ? "" : `<button class="ghost-button" type="button" data-alias-file-action="default" ${busy ? "disabled" : ""}>Use default</button>`}
        </form>
        ${error ? `<p class="modal-error" data-announce="assertive">${escapeHtml(error)}</p>` : ""}
        ${success ? `<p class="profile-success" data-announce="polite">${escapeHtml(success)}</p>` : ""}
        <p class="sync-hint">Loaded with <code>${escapeHtml(state.appState.sourceLine)}</code>${state.appState.shellSourcePresent ? "" : " (not connected yet)"}. Use a file EasyAlias can own completely; it is rewritten on every change.</p>
      </div>`;
}

export function bindAliasFileCard(root: HTMLElement) {
  const card = root.querySelector<HTMLElement>(".alias-file-card");
  if (!card) return;
  card.querySelector<HTMLInputElement>("#alias-file-input")?.addEventListener("input", (event) => {
    draft = (event.target as HTMLInputElement).value;
  });
  card.querySelector<HTMLFormElement>("#alias-file-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const path = (draft ?? card.querySelector<HTMLInputElement>("#alias-file-input")?.value ?? "").trim();
    if (!path) {
      error = `Enter a path, for example ${EXAMPLE_FILE}.`;
      render();
      return;
    }
    void moveTo(path);
  });
  card.querySelector<HTMLButtonElement>('[data-alias-file-action="default"]')?.addEventListener("click", () => {
    void moveTo("");
  });
}
